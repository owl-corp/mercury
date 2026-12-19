use crate::BotData;
use crate::models::{message, user};
use chrono::FixedOffset;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, Set};
use crate::cache::ChannelInfo;
use serenity::all::{MessageType, FullEvent, Message};
use super::utils::wait_for_watch;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub async fn handle_event(
    ctx: &serenity::prelude::Context,
    event: &FullEvent,
    data: &BotData,
) -> Result<(), Error> {
    match event {
        FullEvent::Message { new_message } => {
            handle_new_message(ctx, new_message, data).await?;
        }
        FullEvent::MessageDelete { deleted_message_id, guild_id, .. } => {
            handle_message_delete(deleted_message_id, *guild_id, data).await?;
        }
        FullEvent::MessageDeleteBulk { multiple_deleted_messages_ids, guild_id, .. } => {
            handle_message_delete_bulk(multiple_deleted_messages_ids, *guild_id, data).await?;
        }
        _ => {}
    }
    Ok(())
}

async fn handle_new_message(
    ctx: &serenity::prelude::Context,
    new_message: &Message,
    data: &BotData,
) -> Result<(), Error> {
    let Some(guild_id) = new_message.guild_id else { return Ok(()) };
    if guild_id.get() != data.config.bot.guild_id { return Ok(()) };
    if new_message.author.bot { return Ok(()) };
    
    let skip_types = [MessageType::ThreadCreated, MessageType::AutoModAction];
    if skip_types.contains(&new_message.kind) { return Ok(()) };
    
    wait_for_watch(&data.sync_process_complete_rx).await;
    wait_for_watch(&data.channel_sync_in_progress_rx).await;
    
    let author_id = new_message.author.id.to_string();
    if !data.known_users.contains(new_message.author.id.get()) {
        if user::Entity::find_by_id(&author_id).one(&data.db).await?.is_none() {
            return Ok(());
        }
        data.known_users.insert(new_message.author.id.get());
    }

    // The channel cache avoids a request to the Discord API for each message.
    let info = match data.channel_cache.get(new_message.channel_id) {
        Some(info) => info,
        None => {
            let serenity::all::Channel::Guild(guild_channel) = new_message.channel(&ctx.http).await? else {
                return Ok(());
            };
            let info = ChannelInfo { kind: guild_channel.kind, parent_id: guild_channel.parent_id };

            if let Some(parent_id) = guild_channel.parent_id {
                if data.config.bot.ignore_categories.contains(&parent_id.get()) {
                    return Ok(());
                }
            }

            if info.is_thread() {
                crate::syncer::threads::sync_thread(&data.db, &guild_channel).await?;
            } else {
                crate::syncer::channels::upsert_channel(&data.db, &guild_channel, &data.config).await?;
            }
            data.channel_cache.insert(guild_channel.id, info);
            info
        }
    };

    if let Some(parent_id) = info.parent_id {
        if data.config.bot.ignore_categories.contains(&parent_id.get()) {
            return Ok(());
        }
    }

    let from_thread = info.is_thread();

    let channel_id = if from_thread {
        info.parent_id.unwrap_or(new_message.channel_id).to_string()
    } else {
        new_message.channel_id.to_string()
    };

    let thread_id = if from_thread { Some(new_message.channel_id.to_string()) } else { None };
    let digest_hex = format!("{:x}", md5::compute(new_message.content.as_bytes()));
    let created_at: chrono::DateTime<FixedOffset> = (*new_message.timestamp).into();
    let msg_id = new_message.id.to_string();

    message::Entity::insert(message::ActiveModel {
        id: Set(msg_id),
        channel_id: Set(channel_id),
        thread_id: Set(thread_id),
        author_id: Set(author_id),
        created_at: Set(created_at),
        is_deleted: Set(false),
        content_hash: Set(Some(digest_hex)),
    })
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(message::Column::Id)
            .do_nothing()
            .to_owned()
    )
    .exec(&data.db)
    .await?;

    Ok(())
}

async fn handle_message_delete(
    message_id: &serenity::all::MessageId,
    guild_id: Option<serenity::all::GuildId>,
    data: &BotData,
) -> Result<(), Error> {
    let Some(gid) = guild_id else { return Ok(()) };
    if gid.get() != data.config.bot.guild_id { return Ok(()) };

    message::Entity::update_many()
        .filter(message::Column::Id.eq(message_id.to_string()))
        .col_expr(message::Column::IsDeleted, sea_orm::sea_query::Expr::val(true).into())
        .exec(&data.db)
        .await?;
    Ok(())
}

async fn handle_message_delete_bulk(
    message_ids: &[serenity::all::MessageId],
    guild_id: Option<serenity::all::GuildId>,
    data: &BotData,
) -> Result<(), Error> {
    let Some(gid) = guild_id else { return Ok(()) };
    if gid.get() != data.config.bot.guild_id { return Ok(()) };

    let ids: Vec<String> = message_ids.iter().map(|id| id.to_string()).collect();
    if !ids.is_empty() {
        message::Entity::update_many()
            .filter(message::Column::Id.is_in(ids))
            .col_expr(message::Column::IsDeleted, sea_orm::sea_query::Expr::val(true).into())
            .exec(&data.db)
            .await?;
    }
    Ok(())
}
