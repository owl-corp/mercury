use sea_orm::{Set, EntityTrait};
use serenity::all::{Member, UserPublicFlags};
use chrono::FixedOffset;
use crate::models::user;

pub fn user_flags_to_json(flags: Option<UserPublicFlags>) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    if let Some(f) = flags {
        for (name, _) in f.iter_names() {
            let key = name.to_lowercase();
            map.insert(key, serde_json::Value::Bool(true));
        }
    }
    serde_json::Value::Object(map)
}

pub fn member_to_active_model(member: &Member, staff_role_id: u64) -> user::ActiveModel {
    let is_staff = member.roles.iter().any(|role| role.get() == staff_role_id);
    let flags_json = user_flags_to_json(member.user.public_flags);
    let joined_at: chrono::DateTime<FixedOffset> = member.joined_at.map(|t| (*t).into()).unwrap_or_else(|| chrono::Utc::now().into());
    let created_at: chrono::DateTime<FixedOffset> = (*member.user.created_at()).into();

    user::ActiveModel {
        id: Set(member.user.id.to_string()),
        name: Set(member.user.name.clone()),
        avatar_hash: Set(member.user.avatar.map(|hash| hash.to_string())),
        guild_avatar_hash: Set(member.avatar.map(|hash| hash.to_string())),
        joined_at: Set(joined_at),
        created_at: Set(created_at),
        is_staff: Set(is_staff),
        bot: Set(member.user.bot),
        in_guild: Set(true),
        public_flags: Set(flags_json),
        pending: Set(member.pending),
    }
}

pub async fn upsert_member(db: &sea_orm::DatabaseConnection, member: &Member, staff_role_id: u64) -> Result<(), sea_orm::DbErr> {
    let active_model = member_to_active_model(member, staff_role_id);
    user::Entity::insert(active_model)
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
        .await?;
    Ok(())
}
