use crate::BotData;
use crate::cache::ChannelInfo;
use crate::syncer::channels::{mark_channel_deleted, upsert_channel, upsert_thread};
use serenity::all::FullEvent;
use tracing::debug;

type Error = Box<dyn std::error::Error + Send + Sync>;

/// Applies each channel or thread event to the database and the channel cache.
/// A full guild sync runs only at startup and on a timer.
pub async fn handle_event(
    _ctx: &serenity::prelude::Context,
    event: &FullEvent,
    data: &BotData,
) -> Result<(), Error> {
    match event {
        FullEvent::ChannelCreate { channel } | FullEvent::ChannelUpdate { new: channel, .. } => {
            if channel.guild_id.get() == data.config.bot.guild_id {
                debug!("Channel {} changed. Updating database record.", channel.id);
                data.channel_cache.insert(channel.id, ChannelInfo { kind: channel.kind, parent_id: channel.parent_id });
                upsert_channel(&data.db, channel, &data.config).await?;
            }
        }
        FullEvent::ChannelDelete { channel, .. } => {
            if channel.guild_id.get() == data.config.bot.guild_id {
                debug!("Channel {} deleted. Updating database record.", channel.id);
                data.channel_cache.remove(channel.id);
                mark_channel_deleted(&data.db, channel).await?;
            }
        }
        FullEvent::ThreadCreate { thread } | FullEvent::ThreadUpdate { new: thread, .. } => {
            if thread.guild_id.get() == data.config.bot.guild_id {
                debug!("Thread {} changed. Updating database record.", thread.id);
                upsert_thread(&data.db, &data.channel_cache, thread, &data.config).await?;
            }
        }
        FullEvent::ThreadDelete { thread, .. } => {
            if thread.guild_id.get() == data.config.bot.guild_id {
                data.channel_cache.remove(thread.id);
            }
        }
        _ => {}
    }
    Ok(())
}
