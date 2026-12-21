use std::net::SocketAddr;
use std::time::Duration;

use chrono::Utc;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use sqlx::MySqlPool;
use tracing::{error, info, warn};

use crate::config::Config;

/*
 * Buffered event ready to be written in batches to MySQL.
 */
#[derive(Debug, Clone)]
pub enum DbEvent {
    Frag {
        server_addr: SocketAddr,
        attacker_uid: String,
        victim_uid: String,
        weapon: String,
        headshot: bool,
        event_time: String,
    },
    Chat {
        server_addr: SocketAddr,
        player_uid: String,
        team_only: bool,
        message: String,
        event_time: String,
    },
    PlayerAction {
        server_addr: SocketAddr,
        player_uid: String,
        action: String,
        event_time: String,
    },
    ServerMap {
        server_addr: SocketAddr,
        map: String,
    },
}

#[derive(Clone)]
pub struct Database {
    pool: MySqlPool,
}

impl Database {
    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    pub async fn connect(cfg: &Config) -> Result<Self, sqlx::Error> {
        let opts = MySqlConnectOptions::new()
            .host(&cfg.db_host)
            .port(cfg.db_port)
            .username(&cfg.db_username)
            .password(&cfg.db_password)
            .database(&cfg.db_name);

        let pool = MySqlPoolOptions::new()
            .max_connections(cfg.db_pool_size)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(opts)
            .await?;

        info!(
            "Connected to MySQL at {}:{} (db={}, pool={})",
            cfg.db_host, cfg.db_port, cfg.db_name, cfg.db_pool_size
        );
        Ok(Self { pool })
    }

    /*
     * Flush a batch of events inside a single transaction to minimize round trips
     * and avoid the per-event synchronous query spikes seen in hlstats.pl.
     */
    pub async fn flush_batch(&self, batch: &[DbEvent]) {
        if batch.is_empty() {
            return;
        }

        let mut tx = match self.pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                error!("Failed to start DB transaction for batch of {}: {}", batch.len(), e);
                return;
            }
        };

        for event in batch {
            let result = match event {
                DbEvent::Frag {
                    server_addr,
                    attacker_uid,
                    victim_uid,
                    weapon,
                    headshot,
                    event_time,
                } => {
                    sqlx::query(
                        "INSERT INTO hlstats_Events_Frags (eventTime, serverId, killerId, victimId, weapon, headshot) \
                         VALUES (?, COALESCE((SELECT serverId FROM hlstats_Servers WHERE address=? AND port=? LIMIT 1), 0), \
                         COALESCE((SELECT playerId FROM hlstats_PlayerUniqueIds WHERE uniqueId=? LIMIT 1), 0), \
                         COALESCE((SELECT playerId FROM hlstats_PlayerUniqueIds WHERE uniqueId=? LIMIT 1), 0), ?, ?)",
                    )
                    .bind(event_time)
                    .bind(server_addr.ip().to_string())
                    .bind(server_addr.port())
                    .bind(attacker_uid)
                    .bind(victim_uid)
                    .bind(weapon)
                    .bind(if *headshot { 1i8 } else { 0i8 })
                    .execute(&mut *tx)
                    .await
                }
                DbEvent::Chat {
                    server_addr,
                    player_uid,
                    team_only,
                    message,
                    event_time,
                } => {
                    let msg_mode = if *team_only { "Say Team" } else { "Say" };
                    sqlx::query(
                        "INSERT INTO hlstats_Events_Chat (eventTime, serverId, playerId, message_mode, message) \
                         VALUES (?, COALESCE((SELECT serverId FROM hlstats_Servers WHERE address=? AND port=? LIMIT 1), 0), \
                         COALESCE((SELECT playerId FROM hlstats_PlayerUniqueIds WHERE uniqueId=? LIMIT 1), 0), ?, ?)",
                    )
                    .bind(event_time)
                    .bind(server_addr.ip().to_string())
                    .bind(server_addr.port())
                    .bind(player_uid)
                    .bind(msg_mode)
                    .bind(message)
                    .execute(&mut *tx)
                    .await
                }
                DbEvent::PlayerAction {
                    server_addr,
                    player_uid,
                    action,
                    event_time,
                } => {
                    sqlx::query(
                        "INSERT INTO hlstats_Events_PlayerActions (eventTime, serverId, playerId, actionId) \
                         VALUES (?, COALESCE((SELECT serverId FROM hlstats_Servers WHERE address=? AND port=? LIMIT 1), 0), \
                         COALESCE((SELECT playerId FROM hlstats_PlayerUniqueIds WHERE uniqueId=? LIMIT 1), 0), \
                         COALESCE((SELECT id FROM hlstats_Actions WHERE code=? LIMIT 1), 0))",
                    )
                    .bind(event_time)
                    .bind(server_addr.ip().to_string())
                    .bind(server_addr.port())
                    .bind(player_uid)
                    .bind(action)
                    .execute(&mut *tx)
                    .await
                }
                DbEvent::ServerMap { server_addr, map } => {
                    sqlx::query(
                        "UPDATE hlstats_Servers SET act_map = ? WHERE address = ? AND port = ?",
                    )
                    .bind(map)
                    .bind(server_addr.ip().to_string())
                    .bind(server_addr.port())
                    .execute(&mut *tx)
                    .await
                }
            };

            if let Err(e) = result {
                warn!("DB insert/update error during batch flush: {}", e);
            }
        }

        if let Err(e) = tx.commit().await {
            error!("Failed to commit batch of {} events: {}", batch.len(), e);
        }
    }
}

pub fn now_timestamp() -> String {
    Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
