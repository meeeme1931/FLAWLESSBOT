use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use sqlx::PgPool;
use tokio::sync::RwLock;

use crate::config::Config;

#[derive(Debug, Clone)]
pub struct GuildCacheEntry {
    pub prefix: String,
    pub language: String,
    pub timezone: String,
    pub loaded_at: Instant,
}

#[derive(Clone)]
pub struct BotState {
    pub config: Config,
    pub db: PgPool,
    pub guild_cache: Arc<RwLock<HashMap<i64, GuildCacheEntry>>>,
    pub cooldowns: Arc<RwLock<HashMap<String, Instant>>>,
}

impl BotState {
    pub fn new(config: Config, db: PgPool) -> Self {
        Self {
            config,
            db,
            guild_cache: Arc::new(RwLock::new(HashMap::new())),
            cooldowns: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}
