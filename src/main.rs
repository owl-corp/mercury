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

pub struct BotData {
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
                            let db = data.db.clone();
                            let ctx = ctx.clone();
                            let config = data.config.clone();
                            let data_arc = data.clone();
                            let sync_complete_tx = data.sync_process_complete_tx.clone();
                            let chan_sync_tx = data.channel_sync_in_progress_tx.clone();
                            let guild = guild.clone();

                            tokio::spawn(async move {
                                info!("Starting background startup sync for guild {}", guild.id);
                                let partial_guild = guild.id.to_partial_guild(&ctx.http).await.expect("Failed to convert Guild to PartialGuild");
                                if let Err(e) = crate::syncer::sync_channels(&db, &ctx, &partial_guild, &config, &chan_sync_tx).await {
                                    error!("Error syncing channels on startup: {e}");
                                }
                                if let Err(e) = crate::syncer::sync_users(&db, &ctx, &guild, &config, &data_arc, &sync_complete_tx).await {
                                    error!("Error syncing users on startup: {e}");
                                }
                                info!("Startup sync finished.");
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
