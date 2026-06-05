# Creating Migrations

Mercury uses [SeaORM](https://www.sea-ql.org/SeaORM/) for database management and migrations. Migrations are written in Rust and are located in the `src/migrations/` directory.

## Migration Structure

Each migration is a separate file that implements the `MigrationTrait`. By convention, migrations are named using the format `mYYYYMMDD_HHMMSS_description.rs`.

### Example Migration

```rust
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();

        db.execute_unprepared("CREATE TABLE IF NOT EXISTS new_table (
            id VARCHAR PRIMARY KEY,
            name VARCHAR NOT NULL
        )").await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("DROP TABLE IF EXISTS new_table").await?;
        Ok(())
    }
}
```

## Steps to Add a New Migration

1. **Generate a new migration file** using the SeaORM CLI:

   ```bash
   sea migrate generate "your description" -d src/migrations
   ```

   This will create a new file in `src/migrations/` with the correct timestamp and boilerplate.

2. **Implement the `MigrationTrait`** in the generated file with your `up` and `down` logic. You can use raw SQL via `execute_unprepared` or use the SeaORM fluent API.

## Running Migrations

Mercury is configured to run migrations automatically when the application starts. There is no need to run a separate command to apply them.

If you wish to use the SeaORM CLI for generating or managing migrations, you can install it via:

```bash
cargo install sea-orm-cli
```

However, note that Mercury's migration setup is integrated directly into the main binary.
