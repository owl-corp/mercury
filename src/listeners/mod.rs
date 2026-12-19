mod channels;
mod members;
mod messages;
mod utils;

use std::sync::Arc;
use crate::BotData;
use serenity::all::FullEvent;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub async fn event_handler(
    ctx: &serenity::prelude::Context,
    event: &FullEvent,
    _framework: poise::FrameworkContext<'_, Arc<BotData>, Error>,
    data: &Arc<BotData>,
) -> Result<(), Error> {
    // Record event timestamp for status command
    let now_ts = chrono::Utc::now().timestamp() as u64;
    data.last_event_received.store(now_ts, std::sync::atomic::Ordering::Relaxed);

    channels::handle_event(ctx, event, data).await?;
    members::handle_event(ctx, event, data).await?;
    messages::handle_event(ctx, event, data).await?;

    if let FullEvent::GuildMembersChunk { chunk } = event {
        // Clone only the chunks that the startup sync requested.
        if chunk.nonce.as_deref() != Some("startup_sync") {
            return Ok(());
        }
        let tx_lock = data.member_chunk_tx.lock().await;
        if let Some(tx) = &*tx_lock {
            let _ = tx.send(chunk.clone()).await;
        }
    }

    Ok(())
}
