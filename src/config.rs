use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub discord_token: String,
    pub database_url: String,
    pub owner_ids: Vec<u64>,
    pub dev_guild_id: Option<u64>,
    pub default_prefix: String,
    pub port: u16,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let discord_token = env::var("DISCORD_TOKEN")
            .map_err(|_| "Falta la variable de entorno DISCORD_TOKEN".to_string())?;
        if discord_token.trim().is_empty() {
            return Err("DISCORD_TOKEN está vacío".to_string());
        }

        let database_url = env::var("DATABASE_URL")
            .map_err(|_| "Falta la variable de entorno DATABASE_URL".to_string())?;
        if database_url.trim().is_empty() {
            return Err("DATABASE_URL está vacía".to_string());
        }

        let owner_ids = env::var("OWNER_IDS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| s.trim().parse::<u64>().ok())
            .collect();

        let dev_guild_id = env::var("DEV_GUILD_ID")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());

        let default_prefix = env::var("DEFAULT_PREFIX")
            .unwrap_or_else(|_| "!".to_string());

        let port = env::var("PORT")
            .unwrap_or_else(|_| "10000".to_string())
            .parse::<u16>()
            .map_err(|_| "PORT debe ser un número de puerto válido".to_string())?;

        Ok(Self {
            discord_token,
            database_url,
            owner_ids,
            dev_guild_id,
            default_prefix,
            port,
        })
    }
}
