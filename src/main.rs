mod cache;
mod config;
mod database;
mod models;
mod migrations;
mod syncer;
mod listeners;
mod commands;

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Time between full channel and thread syncs.
const FULL_CHANNEL_SYNC_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

pub struct BotData {
    pub channel_cache: crate::cache::ChannelCache,
    pub known_users: crate::cache::KnownUsers,
    pub config: crate::config::Config,
    pub db: sea_orm::DatabaseConnection,
    pub last_event_received: AtomicU64,
    pub sync_process_complete_rx: tokio::sync::watch::Receiver<bool>,
    pub sync_process_complete_tx: tokio::sync::watch::Sender<bool>,
    pub channel_sync_in_progress_rx: tokio::sync::watch::Receiver<bool>,
    pub channel_sync_in_progress_tx: tokio::sync::watch::Sender<bool>,
    pub is_synced: Arc<AtomicBool>,
    pub member_chunk_tx: tokio::sync::Mutex<Option<tokio::sync::mpsc::Sender<serenity::all::GuildMembersChunkEvent>>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = crate::config::Config::load()?;

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&config.bot.log_level));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .init();

    info!("Loaded configuration successfully.");

    let db = crate::database::connect_and_migrate(&config.build_db_uri(), config.database.log_queries).await?;

    let (sync_process_complete_tx, sync_process_complete_rx) = tokio::sync::watch::channel(false);
    let (channel_sync_in_progress_tx, channel_sync_in_progress_rx) = tokio::sync::watch::channel(false);

    let bot_data = Arc::new(BotData {
        channel_cache: Default::default(),
        known_users: Default::default(),
        config: config.clone(),
        db,
        last_event_received: AtomicU64::new(chrono::Utc::now().timestamp() as u64),
        sync_process_complete_rx,
        sync_process_complete_tx,
        channel_sync_in_progress_rx,
        channel_sync_in_progress_tx,
        is_synced: Arc::new(AtomicBool::new(false)),
        member_chunk_tx: tokio::sync::Mutex::new(None),
    });

    let options = poise::FrameworkOptions {
        commands: vec![commands::status()],
        prefix_options: poise::PrefixFrameworkOptions {
            prefix: Some("hg-".to_string()),
            ..Default::default()
        },
        event_handler: |ctx, event, framework, data| {
            Box::pin(async move {
                // Handle startup sync on GuildCreate
                if let serenity::all::FullEvent::GuildCreate { guild, .. } = event {
                    if guild.id.get() == data.config.bot.guild_id {
                        let is_synced = data.is_synced.swap(true, std::sync::atomic::Ordering::Relaxed);
                        if !is_synced {
                            let ctx = ctx.clone();
                            let data_arc = data.clone();
                            let guild_id = guild.id;

                            tokio::spawn(async move {
                                info!("Starting background startup sync for guild {}", guild_id);
                                let partial_guild = guild_id.to_partial_guild(&ctx.http).await.expect("Failed to convert Guild to PartialGuild");
                                let channel_result = crate::syncer::sync_channels(&data_arc.db, &ctx, &partial_guild, &data_arc.config, &data_arc.channel_cache).await;
                                // Release the waiting message handlers even when the sync fails.
                                let _ = data_arc.channel_sync_in_progress_tx.send(true);
                                if let Err(e) = channel_result {
                                    error!("Error syncing channels on startup: {e}");
                                }
                                if let Err(e) = crate::syncer::sync_users(&data_arc.db, &ctx, guild_id, &data_arc.config, &data_arc, &data_arc.sync_process_complete_tx).await {
                                    error!("Error syncing users on startup: {e}");
                                }
                                let _ = data_arc.sync_process_complete_tx.send(true);
                                info!("Startup sync finished.");

                                // Correct any state that the gateway events missed.
                                let mut interval = tokio::time::interval_at(
                                    tokio::time::Instant::now() + FULL_CHANNEL_SYNC_INTERVAL,
                                    FULL_CHANNEL_SYNC_INTERVAL,
                                );
                                loop {
                                    interval.tick().await;
                                    match guild_id.to_partial_guild(&ctx.http).await {
                                        Ok(partial_guild) => {
                                            if let Err(e) = crate::syncer::sync_channels(&data_arc.db, &ctx, &partial_guild, &data_arc.config, &data_arc.channel_cache).await {
                                                error!("Error syncing channels on timer: {e}");
                                            }
                                        }
                                        Err(e) => error!("Error fetching guild on timer: {e}"),
                                    }
                                }
                            });
                        }
                    }
                }

                crate::listeners::event_handler(ctx, event, framework, data).await
            })
        },
        ..Default::default()
    };

    let intents = serenity::all::GatewayIntents::GUILDS
        | serenity::all::GatewayIntents::GUILD_MEMBERS
        | serenity::all::GatewayIntents::GUILD_MESSAGES
        | serenity::all::GatewayIntents::MESSAGE_CONTENT;

    info!("Starting bot...");
    let token = config.bot.token.clone();
    let framework = poise::Framework::builder()
        .options(options)
        .setup(|_ctx, _ready, _framework| {
            Box::pin(async move {
                info!("Connected to Discord Gateway.");
                Ok(bot_data)
            })
        })
        .build();

    let mut client = serenity::all::ClientBuilder::new(&token, intents)
        .framework(framework)
        .await?;

    client.start().await?;

    Ok(())
}
