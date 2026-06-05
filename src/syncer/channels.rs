use sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set
};
use serenity::all::{
    ChannelType, PartialGuild, GuildChannel
};
use tracing::info;
use crate::models::{category, channel};
use super::threads::sync_thread_archive_state;

pub async fn sync_channels(
    db: &DatabaseConnection,
    ctx: &serenity::prelude::Context,
    guild: &PartialGuild,
    config: &crate::config::Config,
    channel_sync_in_progress_tx: &tokio::sync::watch::Sender<bool>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = channel_sync_in_progress_tx.send(false);

    let channels_map = guild.channels(&ctx.http).await?;

    sync_categories(db, &channels_map).await?;
    sync_regular_channels(db, &channels_map, config).await?;
    sync_active_threads(db, ctx, guild, &channels_map, config).await?;

    info!("Finished synchronising guild.");
    let _ = channel_sync_in_progress_tx.send(true);
    Ok(())
}

async fn sync_categories(
    db: &DatabaseConnection,
    channels_map: &std::collections::HashMap<serenity::all::ChannelId, GuildChannel>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Beginning category synchronisation process");
    let categories: Vec<&GuildChannel> = channels_map.values()
        .filter(|c| c.kind == ChannelType::Category)
        .collect();

    for cat in &categories {
        let cat_id = cat.id.to_string();
        let name = cat.name.clone();

        category::Entity::insert(category::ActiveModel {
            id: Set(cat_id),
            name: Set(name),
            deleted: Set(false),
        })
        .on_conflict(
            sea_orm::sea_query::OnConflict::column(category::Column::Id)
                .update_column(category::Column::Name)
                .to_owned()
        )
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
    channels_map: &std::collections::HashMap<serenity::all::ChannelId, GuildChannel>,
    config: &crate::config::Config,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Beginning channel synchronisation process");
    let non_categories: Vec<&GuildChannel> = channels_map.values()
        .filter(|c| c.kind != ChannelType::Category && !matches!(c.kind, ChannelType::NewsThread | ChannelType::PublicThread | ChannelType::PrivateThread))
        .collect();

    for chan in &non_categories {
        if let Some(cat_id) = chan.parent_id {
            if config.bot.ignore_categories.contains(&cat_id.get()) {
                continue;
            }
        }

        let is_staff = config.bot.staff_channels.contains(&chan.id.get()) ||
            chan.parent_id.map_or(false, |id| config.bot.staff_categories.contains(&id.get()));

        channel::Entity::insert(channel::ActiveModel {
            id: Set(chan.id.to_string()),
            name: Set(chan.name.clone()),
            category_id: Set(chan.parent_id.map(|id| id.to_string())),
            is_staff: Set(is_staff),
            deleted: Set(false),
        })
        .on_conflict(
            sea_orm::sea_query::OnConflict::column(channel::Column::Id)
                .update_columns([channel::Column::Name, channel::Column::CategoryId, channel::Column::IsStaff])
                .to_owned()
        )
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
    channels_map: &std::collections::HashMap<serenity::all::ChannelId, GuildChannel>,
    config: &crate::config::Config,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Beginning thread synchronisation process");
    let active_threads = guild.get_active_threads(&ctx.http).await?;
    let mut active_thread_ids = Vec::new();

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

        crate::syncer::threads::sync_thread(db, t).await?;
    }

    sync_thread_archive_state(db, &active_thread_ids).await?;
    info!("Thread synchronisation process complete");
    Ok(())
}
