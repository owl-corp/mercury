use std::collections::HashMap;

use sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set
};
use serenity::all::{
    ChannelId, ChannelType, PartialGuild, GuildChannel
};
use tracing::info;
use crate::cache::{is_thread_kind, ChannelCache, ChannelInfo};
use crate::models::{category, channel};
use super::threads::{sync_thread, sync_thread_archive_state, sync_threads};

type SyncError = Box<dyn std::error::Error + Send + Sync>;

/// Number of rows in one bulk statement. Postgres allows 65535 bind parameters.
const BATCH_SIZE: usize = 1000;

fn category_model(cat: &GuildChannel) -> category::ActiveModel {
    category::ActiveModel {
        id: Set(cat.id.to_string()),
        name: Set(cat.name.clone()),
        deleted: Set(false),
    }
}

fn category_conflict() -> sea_orm::sea_query::OnConflict {
    sea_orm::sea_query::OnConflict::column(category::Column::Id)
        .update_column(category::Column::Name)
        .to_owned()
}

/// Returns `None` when the channel belongs to an ignored category.
fn channel_model(chan: &GuildChannel, config: &crate::config::Config) -> Option<channel::ActiveModel> {
    if let Some(cat_id) = chan.parent_id {
        if config.bot.ignore_categories.contains(&cat_id.get()) {
            return None;
        }
    }

    let is_staff = config.bot.staff_channels.contains(&chan.id.get()) ||
        chan.parent_id.map_or(false, |id| config.bot.staff_categories.contains(&id.get()));

    Some(channel::ActiveModel {
        id: Set(chan.id.to_string()),
        name: Set(chan.name.clone()),
        category_id: Set(chan.parent_id.map(|id| id.to_string())),
        is_staff: Set(is_staff),
        deleted: Set(false),
    })
}

fn channel_conflict() -> sea_orm::sea_query::OnConflict {
    sea_orm::sea_query::OnConflict::column(channel::Column::Id)
        .update_columns([channel::Column::Name, channel::Column::CategoryId, channel::Column::IsStaff])
        .to_owned()
}

/// Writes one category or one regular channel to the database.
pub async fn upsert_channel(
    db: &DatabaseConnection,
    chan: &GuildChannel,
    config: &crate::config::Config,
) -> Result<(), SyncError> {
    if chan.kind == ChannelType::Category {
        category::Entity::insert(category_model(chan))
            .on_conflict(category_conflict())
            .exec(db)
            .await?;
    } else if let Some(model) = channel_model(chan, config) {
        channel::Entity::insert(model)
            .on_conflict(channel_conflict())
            .exec(db)
            .await?;
    }
    Ok(())
}

/// Marks a deleted category or channel, and archives the threads of the channel.
pub async fn mark_channel_deleted(db: &DatabaseConnection, chan: &GuildChannel) -> Result<(), SyncError> {
    let id = chan.id.to_string();
    if chan.kind == ChannelType::Category {
        category::Entity::update_many()
            .filter(category::Column::Id.eq(id))
            .col_expr(category::Column::Deleted, sea_orm::sea_query::Expr::val(true).into())
            .exec(db)
            .await?;
    } else {
        channel::Entity::update_many()
            .filter(channel::Column::Id.eq(id.clone()))
            .col_expr(channel::Column::Deleted, sea_orm::sea_query::Expr::val(true).into())
            .exec(db)
            .await?;
        crate::models::thread::Entity::update_many()
            .filter(crate::models::thread::Column::ParentChannelId.eq(id))
            .col_expr(crate::models::thread::Column::Archived, sea_orm::sea_query::Expr::val(true).into())
            .exec(db)
            .await?;
    }
    Ok(())
}

/// Returns true when the thread sits in an ignored category.
pub fn is_thread_ignored(
    thread: &GuildChannel,
    cache: &ChannelCache,
    config: &crate::config::Config,
) -> bool {
    thread
        .parent_id
        .and_then(|parent_id| cache.get(parent_id))
        .and_then(|parent| parent.parent_id)
        .map_or(false, |cat_id| config.bot.ignore_categories.contains(&cat_id.get()))
}

/// Writes one thread to the database and records it in the cache.
pub async fn upsert_thread(
    db: &DatabaseConnection,
    cache: &ChannelCache,
    thread: &GuildChannel,
    config: &crate::config::Config,
) -> Result<(), SyncError> {
    if is_thread_ignored(thread, cache, config) {
        return Ok(());
    }
    sync_thread(db, thread).await?;
    cache.insert(thread.id, ChannelInfo { kind: thread.kind, parent_id: thread.parent_id });
    Ok(())
}

pub async fn sync_channels(
    db: &DatabaseConnection,
    ctx: &serenity::prelude::Context,
    guild: &PartialGuild,
    config: &crate::config::Config,
    cache: &ChannelCache,
) -> Result<(), SyncError> {
    let channels_map = guild.channels(&ctx.http).await?;

    sync_categories(db, &channels_map).await?;
    sync_regular_channels(db, &channels_map, config).await?;

    // Fill the cache before the thread sync so ignored categories resolve.
    let mut layout: HashMap<ChannelId, ChannelInfo> = channels_map
        .values()
        .filter(|c| !is_thread_kind(c.kind))
        .map(|c| (c.id, ChannelInfo { kind: c.kind, parent_id: c.parent_id }))
        .collect();
    cache.replace(layout.clone());

    sync_active_threads(db, ctx, guild, &channels_map, config, &mut layout).await?;
    cache.replace(layout);

    info!("Finished synchronising guild.");
    Ok(())
}

async fn sync_categories(
    db: &DatabaseConnection,
    channels_map: &HashMap<ChannelId, GuildChannel>,
) -> Result<(), SyncError> {
    info!("Beginning category synchronisation process");
    let categories: Vec<&GuildChannel> = channels_map.values()
        .filter(|c| c.kind == ChannelType::Category)
        .collect();

    for batch in categories.chunks(BATCH_SIZE) {
        category::Entity::insert_many(batch.iter().map(|c| category_model(c)))
            .on_conflict(category_conflict())
            .exec(db)
            .await?;
    }

    let current_cat_ids: Vec<String> = categories.iter().map(|c| c.id.to_string()).collect();
    category::Entity::update_many()
        .filter(category::Column::Id.is_not_in(current_cat_ids))
        .col_expr(category::Column::Deleted, sea_orm::sea_query::Expr::val(true).into())
        .exec(db)
        .await?;

    info!("Category synchronisation process complete");
    Ok(())
}

async fn sync_regular_channels(
    db: &DatabaseConnection,
    channels_map: &HashMap<ChannelId, GuildChannel>,
    config: &crate::config::Config,
) -> Result<(), SyncError> {
    info!("Beginning channel synchronisation process");
    let non_categories: Vec<&GuildChannel> = channels_map.values()
        .filter(|c| c.kind != ChannelType::Category && !is_thread_kind(c.kind))
        .collect();

    let models: Vec<channel::ActiveModel> = non_categories
        .iter()
        .filter_map(|chan| channel_model(chan, config))
        .collect();

    for batch in models.chunks(BATCH_SIZE) {
        channel::Entity::insert_many(batch.to_vec())
            .on_conflict(channel_conflict())
            .exec(db)
            .await?;
    }

    let current_chan_ids: Vec<String> = non_categories.iter().map(|c| c.id.to_string()).collect();
    channel::Entity::update_many()
        .filter(channel::Column::Id.is_not_in(current_chan_ids))
        .col_expr(channel::Column::Deleted, sea_orm::sea_query::Expr::val(true).into())
        .exec(db)
        .await?;

    info!("Channel synchronisation process complete");
    Ok(())
}

async fn sync_active_threads(
    db: &DatabaseConnection,
    ctx: &serenity::prelude::Context,
    guild: &PartialGuild,
    channels_map: &HashMap<ChannelId, GuildChannel>,
    config: &crate::config::Config,
    layout: &mut HashMap<ChannelId, ChannelInfo>,
) -> Result<(), SyncError> {
    info!("Beginning thread synchronisation process");
    let active_threads = guild.get_active_threads(&ctx.http).await?;
    let mut active_thread_ids = Vec::new();
    let mut threads_to_sync: Vec<&GuildChannel> = Vec::new();

    for t in &active_threads.threads {
        if let Some(parent_id) = t.parent_id {
            if let Some(parent_chan) = channels_map.get(&parent_id) {
                if let Some(cat_id) = parent_chan.parent_id {
                    if config.bot.ignore_categories.contains(&cat_id.get()) {
                        continue;
                    }
                }
            }
        }

        active_thread_ids.push(t.id.to_string());
        threads_to_sync.push(t);
    }

    sync_threads(db, &threads_to_sync).await?;
    for t in &threads_to_sync {
        layout.insert(t.id, ChannelInfo { kind: t.kind, parent_id: t.parent_id });
    }

    sync_thread_archive_state(db, &active_thread_ids).await?;
    info!("Thread synchronisation process complete");
    Ok(())
}
