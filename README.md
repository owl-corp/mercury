# Mercury

Mercury is a high-performance metrics collection tool for Discord servers, written in Rust. It is designed to track and store guild engagement data, serving as the successor to [Metricity](https://github.com/python-discord/metricity).

## Features

- **Channel & User Sync**: Automatically synchronizes channel and user states on startup.
- **Message Tracking**: Captures message events to track activity across the guild.
- **Thread Support**: Full support for Discord threads and their metadata.
- **Privacy Friendly**: Only collects data necessary for metrics, message data is hashed before storage.

## Getting Started

### Prerequisites

- [Rust](https://www.rust-lang.org/) (2024 edition or later)
- [PostgreSQL](https://www.postgresql.org/)

### Installation

1. Clone the repository:
   ```bash
   git clone https://github.com/owl-corp/mercury.git
   cd mercury
   ```

2. Configure the application:
   Copy the default configuration and update it with your credentials:
   ```bash
   cp config.toml config.local.toml
   export CONFIG_LOCATION=config.local.toml
   ```
   Alternatively, you can set the following environment variables:
   - `BOT_TOKEN`: Your Discord bot token.
   - `DATABASE_URI`: Your PostgreSQL connection string (e.g., `postgresql://user:pass@localhost/mercury`).

3. Run the application:
   ```bash
   cargo run
   ```

## Documentation

- [Creating Migrations](./docs/creating-migrations.md)

## License

This project is licensed under the MIT License. See the [LICENSE](./metricity/LICENSE) file for details.
