use sea_orm::{
    DatabaseConnection, EntityTrait, QueryFilter, ColumnTrait, QuerySelect
};
use serenity::all::GuildId;
use serenity::gateway::ChunkGuildFilter;
use tracing::{error, info};
use crate::models::user;
use super::flags::member_to_active_model;
use std::collections::HashSet;
use futures::StreamExt;

/// Longest wait for one member chunk from the gateway.
const CHUNK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

pub async fn sync_users(
    db: &DatabaseConnection,
    ctx: &serenity::prelude::Context,
    guild_id: GuildId,
    config: &crate::config::Config,
    data: &crate::BotData,
    sync_process_complete_tx: &tokio::sync::watch::Sender<bool>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Beginning user synchronisation process for guild {}", guild_id);

    // Shrink buffer size to 20 to limit in-flight member data in RAM
    let (tx, mut rx) = tokio::sync::mpsc::channel(20);
    {
        let mut tx_lock = data.member_chunk_tx.lock().await;
        *tx_lock = Some(tx);
    }

    // Request all members via Gateway
    ctx.shard.chunk_guild(
        guild_id,
        None,
        false, // Don't request presences
        ChunkGuildFilter::Query("".to_string()),
        Some("startup_sync".to_string())
    );

    let staff_role_id = config.bot.staff_role_id;
    let mut guild_member_ids = HashSet::new();
    let mut total_found = 0;
    let mut received_chunks = 0;

    let result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
    loop {
        let chunk = match tokio::time::timeout(CHUNK_TIMEOUT, rx.recv()).await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return Err("Member chunk channel closed before the last chunk".into()),
            Err(_) => return Err("Timed out while waiting for a member chunk".into()),
        };
        if chunk.nonce.as_deref() != Some("startup_sync") {
            continue;
        }

        let chunk_count = chunk.chunk_count;
        let members = chunk.members;
        let chunk_len = members.len();

        let mut active_models = Vec::new();
        for (_, member) in members {
            guild_member_ids.insert(member.user.id.get());
            active_models.push(member_to_active_model(&member, staff_role_id));
        }

        if !active_models.is_empty() {
            let res = user::Entity::insert_many(active_models)
                .on_conflict(
                    sea_orm::sea_query::OnConflict::column(user::Column::Id)
                        .update_columns([
                            user::Column::Name,
                            user::Column::AvatarHash,
                            user::Column::GuildAvatarHash,
                            user::Column::JoinedAt,
                            user::Column::IsStaff,
                            user::Column::Bot,
                            user::Column::InGuild,
                            user::Column::PublicFlags,
                            user::Column::Pending,
                        ])
                        .to_owned()
                )
                .exec(db)
                .await;

            if let Err(e) = res {
                error!("Error upserting user chunk to database: {e}");
            } else {
                total_found += chunk_len;
            }
        }

        received_chunks += 1;
        if received_chunks == chunk_count {
            return Ok(());
        }
    }
    }.await;

    {
        let mut tx_lock = data.member_chunk_tx.lock().await;
        *tx_lock = None;
    }

    // Stop here on a partial member list. Otherwise the sync marks present members as off-guild.
    result?;

    info!("User upsert complete. Found {} members. Beginning in_guild sync", total_found);

    let mut users_to_mark_off_guild = Vec::new();
    let mut db_stream = user::Entity::find()
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::InGuild.eq(true))
        .into_tuple::<String>()
        .stream(db)
        .await?;

    while let Some(res) = db_stream.next().await {
        let db_id_str = res?;
        if let Ok(db_id_u64) = db_id_str.parse::<u64>() {
            if !guild_member_ids.contains(&db_id_u64) {
                users_to_mark_off_guild.push(db_id_str);
            }
        }
    }

    let off_guild_count = users_to_mark_off_guild.len();
    if !users_to_mark_off_guild.is_empty() {
        info!("Marking {} users as off-guild", off_guild_count);
        for chunk in users_to_mark_off_guild.chunks(10000) {
            user::Entity::update_many()
                .filter(user::Column::Id.is_in(chunk.to_owned()))
                .col_expr(user::Column::InGuild, sea_orm::sea_query::Expr::val(false).into())
                .exec(db)
                .await?;
        }
    }

    info!("User in_guild sync complete. Marked {} users as off-guild", off_guild_count);
    info!("User sync complete");
    let _ = sync_process_complete_tx.send(true);
    Ok(())
}
