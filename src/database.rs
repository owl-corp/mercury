use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use std::time::Duration;
use tracing::info;
use crate::migrations::{Migrator, MigratorTrait};

pub async fn connect_and_migrate(uri: &str, log_queries: bool) -> Result<DatabaseConnection, sea_orm::DbErr> {
    let mut opt = ConnectOptions::new(uri.to_owned());
    opt.max_connections(10)
        .min_connections(2)
        .connect_timeout(Duration::from_secs(8))
        .acquire_timeout(Duration::from_secs(8))
        .idle_timeout(Duration::from_secs(600))
        .max_lifetime(Duration::from_secs(1800))
        .sqlx_logging(log_queries);

    info!("Connecting to database...");
    let db = Database::connect(opt).await?;
    info!("Connected to database. Running migrations...");
    Migrator::up(&db, None).await?;
    info!("Database migrations complete.");
    Ok(db)
}
