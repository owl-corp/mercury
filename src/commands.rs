use std::sync::Arc;
use std::sync::atomic::Ordering;
use crate::BotData;

type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Arc<BotData>, Error>;

#[poise::command(prefix_command, guild_only, rename = "status")]
pub async fn status(ctx: Context<'_>) -> Result<(), Error> {
    let data = ctx.data();
    
    // Check guild_id matches configured guild_id
    let guild_id = match ctx.guild_id() {
        Some(g) => g.get(),
        None => return Ok(()),
    };
    if guild_id != data.config.bot.guild_id {
        return Ok(());
    }

    // Check staff role
    let member = match ctx.author_member().await {
        Some(m) => m,
        None => return Ok(()),
    };
    let has_staff_role = member.roles.iter().any(|role| role.get() == data.config.bot.staff_role_id);
    if !has_staff_role {
        return Ok(());
    }

    // Command processing time
    let created_ms = ctx.created_at().timestamp_millis();
    let now_ms = chrono::Utc::now().timestamp_millis();
    let bot_ping = now_ms - created_ms;
    let bot_ping_str = if bot_ping <= 0 {
        "Your clock is out of sync, could not calculate ping.".to_string()
    } else {
        format!("{bot_ping:.3} ms")
    };

    // Discord API Latency from ShardManager
    let shard_manager = ctx.framework().shard_manager.clone();
    let runners = shard_manager.runners.lock().await;
    let shard_id = ctx.serenity_context().shard_id;
    let discord_ping_str = if let Some(runner) = runners.get(&shard_id) {
        if let Some(latency) = runner.latency {
            format!("{:.3} ms", latency.as_secs_f64() * 1000.0)
        } else {
            "N/A".to_string()
        }
    } else {
        "N/A".to_string()
    };

    let last_event_ts = data.last_event_received.load(Ordering::Relaxed);
    let last_event = format!("<t:{last_event_ts}>");

    let current_user = ctx.serenity_context().http.get_current_user().await?;
    let intro_message = format!("Hello, I'm {}. I insert all your data into a GDPR-compliant database.", current_user.name);

    ctx.send(poise::CreateReply::default().embed(
        serenity::all::CreateEmbed::new()
            .title("Status")
            .description(intro_message)
            .field("Command processing time", bot_ping_str, false)
            .field("Last event received", last_event, false)
            .field("Discord API latency", discord_ping_str, false)
    )).await?;

    Ok(())
}
