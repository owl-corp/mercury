use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        
        db.execute_unprepared("CREATE TABLE IF NOT EXISTS categories (
            id VARCHAR PRIMARY KEY,
            name VARCHAR NOT NULL,
            deleted BOOLEAN NOT NULL DEFAULT FALSE
        )").await?;

        db.execute_unprepared("CREATE TABLE IF NOT EXISTS channels (
            id VARCHAR PRIMARY KEY,
            name VARCHAR NOT NULL,
            category_id VARCHAR REFERENCES categories(id) ON DELETE CASCADE,
            is_staff BOOLEAN NOT NULL,
            deleted BOOLEAN NOT NULL DEFAULT FALSE
        )").await?;

        db.execute_unprepared("CREATE TABLE IF NOT EXISTS threads (
            id VARCHAR PRIMARY KEY,
            parent_channel_id VARCHAR NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
            created_at TIMESTAMP WITH TIME ZONE NOT NULL,
            name VARCHAR NOT NULL,
            archived BOOLEAN NOT NULL,
            auto_archive_duration INTEGER NOT NULL,
            locked BOOLEAN NOT NULL,
            type VARCHAR NOT NULL
        )").await?;
        
        db.execute_unprepared("CREATE INDEX IF NOT EXISTS ix_threads_type ON threads (type)").await?;

        db.execute_unprepared("CREATE TABLE IF NOT EXISTS users (
            id VARCHAR PRIMARY KEY,
            name VARCHAR NOT NULL,
            avatar_hash VARCHAR,
            guild_avatar_hash VARCHAR,
            joined_at TIMESTAMP WITH TIME ZONE NOT NULL,
            created_at TIMESTAMP WITH TIME ZONE NOT NULL,
            is_staff BOOLEAN NOT NULL,
            bot BOOLEAN NOT NULL DEFAULT FALSE,
            in_guild BOOLEAN NOT NULL DEFAULT FALSE,
            public_flags JSONB NOT NULL DEFAULT '{}',
            pending BOOLEAN NOT NULL DEFAULT FALSE
        )").await?;

        db.execute_unprepared("CREATE TABLE IF NOT EXISTS messages (
            id VARCHAR PRIMARY KEY,
            channel_id VARCHAR NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
            thread_id VARCHAR REFERENCES threads(id) ON DELETE CASCADE,
            author_id VARCHAR NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TIMESTAMP WITH TIME ZONE NOT NULL,
            is_deleted BOOLEAN NOT NULL DEFAULT FALSE,
            content_hash VARCHAR
        )").await?;

        db.execute_unprepared("CREATE INDEX IF NOT EXISTS ix_messages_channel_id ON messages (channel_id)").await?;
        db.execute_unprepared("CREATE INDEX IF NOT EXISTS ix_messages_thread_id ON messages (thread_id)").await?;
        db.execute_unprepared("CREATE INDEX IF NOT EXISTS ix_messages_author_id ON messages (author_id)").await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("DROP TABLE IF EXISTS messages").await?;
        db.execute_unprepared("DROP TABLE IF EXISTS users").await?;
        db.execute_unprepared("DROP TABLE IF EXISTS threads").await?;
        db.execute_unprepared("DROP TABLE IF EXISTS channels").await?;
        db.execute_unprepared("DROP TABLE IF EXISTS categories").await?;
        Ok(())
    }
}
