use sea_orm::{Set, EntityTrait};
use serenity::all::{GuildMemberUpdateEvent, ImageHash, Member, RoleId, Timestamp, User, UserPublicFlags};
use chrono::FixedOffset;
use crate::models::user;

/// Public flag names and bits as Metricity stored them (discord.py's `PublicUserFlags`).
///
/// Serenity names these flags differently, so they are mapped by bit value.
const PUBLIC_FLAGS: [(&str, u32); 17] = [
    ("staff", 1 << 0),
    ("partner", 1 << 1),
    ("hypesquad", 1 << 2),
    ("bug_hunter", 1 << 3),
    ("hypesquad_bravery", 1 << 6),
    ("hypesquad_brilliance", 1 << 7),
    ("hypesquad_balance", 1 << 8),
    ("early_supporter", 1 << 9),
    ("team_user", 1 << 10),
    ("system", 1 << 12),
    ("bug_hunter_level_2", 1 << 14),
    ("verified_bot", 1 << 16),
    ("verified_bot_developer", 1 << 17),
    ("discord_certified_moderator", 1 << 18),
    ("bot_http_interactions", 1 << 19),
    ("spammer", 1 << 20),
    ("active_developer", 1 << 22),
];

/// Serialise every public flag as a boolean, including those which are unset.
pub fn user_flags_to_json(flags: Option<UserPublicFlags>) -> serde_json::Value {
    let bits = flags.map_or(0, |f| f.bits());
    let map = PUBLIC_FLAGS
        .iter()
        .map(|&(name, bit)| (name.to_string(), serde_json::Value::Bool(bits & bit != 0)))
        .collect();
    serde_json::Value::Object(map)
}

pub fn member_to_active_model(member: &Member, staff_role_id: u64) -> user::ActiveModel {
    build_user_model(
        &member.user,
        &member.roles,
        member.joined_at,
        member.avatar,
        member.pending,
        staff_role_id,
    )
}

/// Builds the user row from the fields of a member update event.
pub fn update_event_to_active_model(event: &GuildMemberUpdateEvent, staff_role_id: u64) -> user::ActiveModel {
    build_user_model(
        &event.user,
        &event.roles,
        Some(event.joined_at),
        event.avatar,
        event.pending,
        staff_role_id,
    )
}

fn build_user_model(
    user: &User,
    roles: &[RoleId],
    joined_at: Option<Timestamp>,
    guild_avatar: Option<ImageHash>,
    pending: bool,
    staff_role_id: u64,
) -> user::ActiveModel {
    let is_staff = roles.iter().any(|role| role.get() == staff_role_id);
    let flags_json = user_flags_to_json(user.public_flags);
    let joined_at: chrono::DateTime<FixedOffset> = joined_at.map(|t| (*t).into()).unwrap_or_else(|| chrono::Utc::now().into());
    let created_at: chrono::DateTime<FixedOffset> = (*user.created_at()).into();

    user::ActiveModel {
        id: Set(user.id.to_string()),
        name: Set(user.name.clone()),
        avatar_hash: Set(user.avatar.map(|hash| hash.to_string())),
        guild_avatar_hash: Set(guild_avatar.map(|hash| hash.to_string())),
        joined_at: Set(joined_at),
        created_at: Set(created_at),
        is_staff: Set(is_staff),
        bot: Set(user.bot),
        in_guild: Set(true),
        public_flags: Set(flags_json),
        pending: Set(pending),
    }
}

pub async fn upsert_member(db: &sea_orm::DatabaseConnection, member: &Member, staff_role_id: u64) -> Result<(), sea_orm::DbErr> {
    upsert_user_model(db, member_to_active_model(member, staff_role_id)).await
}

/// Writes a member update event without a request to the Discord API.
pub async fn upsert_member_update(db: &sea_orm::DatabaseConnection, event: &GuildMemberUpdateEvent, staff_role_id: u64) -> Result<(), sea_orm::DbErr> {
    upsert_user_model(db, update_event_to_active_model(event, staff_role_id)).await
}

async fn upsert_user_model(db: &sea_orm::DatabaseConnection, active_model: user::ActiveModel) -> Result<(), sea_orm::DbErr> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_flags_are_all_false() {
        let json = user_flags_to_json(None);
        let map = json.as_object().unwrap();
        assert_eq!(map.len(), PUBLIC_FLAGS.len());
        assert!(map.values().all(|v| v == false));
    }

    #[test]
    fn flags_use_metricity_names() {
        // Bits as received from Discord: HypeSquad Bravery, spammer and active developer.
        let flags: UserPublicFlags =
            serde_json::from_value(serde_json::json!((1 << 6) | (1 << 20) | (1 << 22))).unwrap();
        let json = user_flags_to_json(Some(flags));
        let set: Vec<&str> = PUBLIC_FLAGS
            .iter()
            .map(|&(name, _)| name)
            .filter(|&name| json[name] == true)
            .collect();
        assert_eq!(set, ["hypesquad_bravery", "spammer", "active_developer"]);
    }
}
