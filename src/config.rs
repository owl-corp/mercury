use serde::Deserialize;
use std::env;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub bot: BotConfig,
    pub database: DatabaseConfig,
}

#[derive(Debug, Deserialize, Clone)]
pub struct BotConfig {
    #[serde(default = "default_log_level")]
    pub log_level: String,
    pub token: String,
    pub guild_id: u64,
    pub staff_role_id: u64,
    #[serde(default)]
    pub staff_categories: Vec<u64>,
    #[serde(default)]
    pub staff_channels: Vec<u64>,
    #[serde(default)]
    pub ignore_categories: Vec<u64>,
}

fn default_log_level() -> String {
    "INFO".to_string()
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    pub uri: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    #[serde(default)]
    pub log_queries: bool,
}

impl Config {
    pub fn build_db_uri(&self) -> String {
        if let Some(ref uri) = self.database.uri {
            // Compat with older asyncpg URIs supported by Metricity
            if uri.starts_with("postgresql+asyncpg://") {
                return uri.replace("postgresql+asyncpg://", "postgresql://");
            }
            return uri.clone();
        }
        let host = self.database.host.as_deref().unwrap_or("127.0.0.1");
        let port = self.database.port.unwrap_or(5432);
        let database = self.database.database.as_deref().unwrap_or("mercury");
        let username = self.database.username.as_deref().unwrap_or("postgres");
        let password = self.database.password.as_deref().unwrap_or("postgres");
        format!("postgresql://{username}:{password}@{host}:{port}/{database}")
    }

    pub fn load() -> Result<Self, String> {
        // Load dotenv file if exists
        let _ = dotenvy::dotenv();

        let default_path = Path::new("config.toml");
        if !default_path.exists() {
            return Err("config.toml is missing".to_string());
        }

        let default_content = fs::read_to_string(default_path)
            .map_err(|e| format!("Failed to read config.toml: {e}"))?;

        let mut merged_val: toml::Value = toml::from_str(&default_content)
            .map_err(|e| format!("Failed to parse config.toml: {e}"))?;

        // Load user configuration override
        let config_location = env::var("CONFIG_LOCATION").ok();
        if let Some(location) = config_location {
            let user_path = Path::new(&location);
            if user_path.exists() {
                let user_content = fs::read_to_string(user_path)
                    .map_err(|e| format!("Failed to read {location}: {e}"))?;
                let user_val: toml::Value = toml::from_str(&user_content)
                    .map_err(|e| format!("Failed to parse {location}: {e}"))?;
                merge_toml(&mut merged_val, user_val);
            }
        }

        // Resolve environment variables
        resolve_env(&mut merged_val, "")?;

        // Deserialize to Config struct
        let config: Config = Config::deserialize(merged_val)
            .map_err(|e| format!("Configuration deserialization failed: {e}"))?;

        Ok(config)
    }
}

fn merge_toml(a: &mut toml::Value, b: toml::Value) {
    match (a, b) {
        (toml::Value::Table(a_table), toml::Value::Table(b_table)) => {
            for (k, v) in b_table {
                if let Some(existing) = a_table.get_mut(&k) {
                    merge_toml(existing, v);
                } else {
                    a_table.insert(k, v);
                }
            }
        }
        (a, b) => {
            *a = b;
        }
    }
}

fn resolve_env(value: &mut toml::Value, path: &str) -> Result<(), String> {
    if let toml::Value::Table(table) = value {
        if let Some(toml::Value::String(env_var)) = table.get("env") {
            let is_optional = match table.get("optional") {
                Some(toml::Value::Boolean(b)) => *b,
                _ => false,
            };
            if let Ok(env_val) = env::var(env_var) {
                *value = toml::Value::String(env_val);
            } else if is_optional {
                return Err(format!("OPTIONAL_ENV_MISSING:{}", env_var));
            } else {
                return Err(format!(
                    "Required config option at '{}' is missing: set environment variable '{}'",
                    path, env_var
                ));
            }
        } else {
            let mut keys_to_remove = Vec::new();
            for (k, v) in table.iter_mut() {
                let sub_path = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                if let Err(e) = resolve_env(v, &sub_path) {
                    if e.starts_with("OPTIONAL_ENV_MISSING:") {
                        keys_to_remove.push(k.clone());
                    } else {
                        return Err(e);
                    }
                }
            }
            for k in keys_to_remove {
                table.remove(&k);
            }
        }
    } else if let toml::Value::Array(arr) = value {
        for (i, v) in arr.iter_mut().enumerate() {
            resolve_env(v, &format!("{path}[{i}]"))?;
        }
    }
    Ok(())
}
