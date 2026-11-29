use sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set
};
use crate::models::thread;
use serenity::all::{AutoArchiveDuration, GuildChannel};
use chrono::FixedOffset;

pub async fn sync_thread(
    db: &DatabaseConnection,
    t: &GuildChannel,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let metadata = t.thread_metadata.as_ref();
    let created_at: chrono::DateTime<FixedOffset> = metadata.and_then(|m| m.create_timestamp).map_or_else(|| chrono::Utc::now().into(), |ts| (*ts).into());
    let auto_archive_duration = metadata.map_or(0, |m| match m.auto_archive_duration {
        AutoArchiveDuration::OneHour => 60,
        AutoArchiveDuration::OneDay => 1440,
        AutoArchiveDuration::ThreeDays => 4320,
        AutoArchiveDuration::OneWeek => 10080,
        AutoArchiveDuration::Unknown(v) => v as i32,
        _ => 0,
    });

    thread::Entity::insert(thread::ActiveModel {
        id: Set(t.id.to_string()),
        parent_channel_id: Set(t.parent_id.map_or_else(String::new, |id| id.to_string())),
        created_at: Set(created_at),
        name: Set(t.name.clone()),
        archived: Set(metadata.map_or(false, |m| m.archived)),
        auto_archive_duration: Set(auto_archive_duration),
        locked: Set(metadata.map_or(false, |m| m.locked)),
        // Matches the discord.py names stored by Metricity, e.g. "public_thread".
        r#type: Set(t.kind.name().to_string()),
    })
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(thread::Column::Id)
            .update_columns([thread::Column::Name, thread::Column::Archived, thread::Column::AutoArchiveDuration, thread::Column::Locked, thread::Column::Type])
            .to_owned()
    )
    .exec(db)
    .await?;

    Ok(())
}

pub async fn sync_thread_archive_state(
    db: &DatabaseConnection,
    active_thread_ids: &[String],
) -> Result<(), sea_orm::DbErr> {
    if !active_thread_ids.is_empty() {
        thread::Entity::update_many()
            .filter(thread::Column::Id.is_in(active_thread_ids.to_owned()))
            .col_expr(thread::Column::Archived, sea_orm::sea_query::Expr::val(false).into())
            .exec(db)
            .await?;

        thread::Entity::update_many()
            .filter(thread::Column::Id.is_not_in(active_thread_ids.to_owned()))
            .col_expr(thread::Column::Archived, sea_orm::sea_query::Expr::val(true).into())
            .exec(db)
            .await?;
    } else {
        thread::Entity::update_many()
            .col_expr(thread::Column::Archived, sea_orm::sea_query::Expr::val(true).into())
            .exec(db)
            .await?;
    }
    Ok(())
}
