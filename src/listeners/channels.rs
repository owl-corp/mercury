use crate::BotData;
use serenity::all::{FullEvent, GuildId};
use tracing::info;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub async fn handle_event(
    ctx: &serenity::prelude::Context,
    event: &FullEvent,
    data: &BotData,
) -> Result<(), Error> {
    match event {
        FullEvent::ChannelCreate { channel } => {
            sync_on_change(ctx, channel.guild_id, data, "Channel created").await?;
        }
        FullEvent::ChannelDelete { channel, .. } => {
            sync_on_change(ctx, channel.guild_id, data, "Channel deleted").await?;
        }
        FullEvent::ChannelUpdate { new, .. } => {
            sync_on_change(ctx, new.guild_id, data, "Channel updated").await?;
        }
        FullEvent::ThreadCreate { thread } => {
            sync_on_change(ctx, thread.guild_id, data, "Thread created").await?;
        }
        FullEvent::ThreadUpdate { new, .. } => {
            sync_on_change(ctx, new.guild_id, data, "Thread updated").await?;
        }
        _ => {}
    }
    Ok(())
}

async fn sync_on_change(
    ctx: &serenity::prelude::Context,
    guild_id: GuildId,
    data: &BotData,
    reason: &str,
) -> Result<(), Error> {
    if guild_id.get() == data.config.bot.guild_id {
        if let Ok(guild) = ctx.http.get_guild(guild_id).await {
            info!("{}. Syncing channels...", reason);
            crate::syncer::sync_channels(&data.db, ctx, &guild, &data.config, &data.channel_sync_in_progress_tx).await?;
        }
    }
    Ok(())
}
