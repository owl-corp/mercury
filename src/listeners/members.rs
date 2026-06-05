use crate::BotData;
use crate::models::user;
use sea_orm::{EntityTrait, ColumnTrait, QueryFilter};
use serenity::all::FullEvent;
use tracing::debug;
use super::utils::wait_for_watch;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub async fn handle_event(
    ctx: &serenity::prelude::Context,
    event: &FullEvent,
    data: &BotData,
) -> Result<(), Error> {
    match event {
        FullEvent::GuildMemberAddition { new_member } => {
            if new_member.guild_id.get() == data.config.bot.guild_id {
                debug!("Member joined. Syncing database user record for {}", new_member.user.name);
                wait_for_watch(&data.sync_process_complete_rx).await;
                crate::syncer::upsert_member(&data.db, new_member, data.config.bot.staff_role_id).await?;
            }
        }
        FullEvent::GuildMemberRemoval { guild_id, user, .. } => {
            if guild_id.get() == data.config.bot.guild_id {
                debug!("Member left. Updating in_guild to false for user ID: {}", user.id);
                wait_for_watch(&data.sync_process_complete_rx).await;
                
                user::Entity::update_many()
                    .filter(user::Column::Id.eq(user.id.to_string()))
                    .col_expr(user::Column::InGuild, sea_orm::sea_query::Expr::val(false).into())
                    .exec(&data.db)
                    .await?;
            }
        }
        FullEvent::GuildMemberUpdate { new, event, .. } => {
            let guild_id = event.guild_id;
            if guild_id.get() == data.config.bot.guild_id {
                wait_for_watch(&data.sync_process_complete_rx).await;
                
                let member = if let Some(m) = new {
                    m.clone()
                } else {
                    ctx.http.get_member(guild_id, event.user.id).await?
                };
                
                crate::syncer::upsert_member(&data.db, &member, data.config.bot.staff_role_id).await?;
            }
        }
        _ => {}
    }
    Ok(())
}
