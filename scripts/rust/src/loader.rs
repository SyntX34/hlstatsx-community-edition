use std::collections::HashMap;
use std::net::SocketAddr;

use sqlx::{MySqlPool, Row};
use tracing::{info, warn};

use crate::game::Game;
use crate::server::Server;

/*
 * Startup loader for hlstats_Options, hlstats_Games, and hlstats_Servers.
 * Mirrors the initialization queries in scripts/hlstats.pl.
 */

pub async fn load_options(pool: &MySqlPool) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let rows = match sqlx::query("SELECT keyname, value FROM hlstats_Options").fetch_all(pool).await {
        Ok(r) => r,
        Err(e) => {
            warn!("Failed to load hlstats_Options: {}", e);
            return map;
        }
    };

    for row in rows {
        let key: String = row.try_get("keyname").unwrap_or_default();
        let val: String = row.try_get("value").unwrap_or_default();
        if !key.is_empty() {
            map.insert(key, val);
        }
    }

    info!("Loaded {} options from hlstats_Options.", map.len());
    map
}

pub async fn load_games(pool: &MySqlPool) -> HashMap<String, Game> {
    let mut games = HashMap::new();
    let rows = match sqlx::query("SELECT code FROM hlstats_Games WHERE hidden = '0'").fetch_all(pool).await {
        Ok(r) => r,
        Err(e) => {
            warn!("Failed to load hlstats_Games: {}", e);
            return games;
        }
    };

    for row in rows {
        let code: String = row.try_get("code").unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        match Game::load(pool, &code).await {
            Ok(game) => {
                games.insert(code, game);
            }
            Err(e) => warn!("Skipping game '{}': {}", code, e),
        }
    }

    info!("Loaded {} active games from hlstats_Games.", games.len());
    games
}

pub async fn load_servers(pool: &MySqlPool) -> HashMap<SocketAddr, Server> {
    let mut servers = HashMap::new();
    let rows = match sqlx::query(
        "SELECT serverId, address, port, name, rcon_password, game, publicaddress, max_players \
         FROM hlstats_Servers",
    )
    .fetch_all(pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!("Failed to load hlstats_Servers: {}", e);
            return servers;
        }
    };

    for row in rows {
        let id: i32 = row.try_get("serverId").unwrap_or(0);
        let address: String = row.try_get("address").unwrap_or_default();
        let port: i32 = row.try_get("port").unwrap_or(27015);
        let name: String = row.try_get("name").unwrap_or_default();
        let rcon_pass: String = row.try_get("rcon_password").unwrap_or_default();
        let game: String = row.try_get("game").unwrap_or_default();
        let public_address: String = row.try_get("publicaddress").unwrap_or_default();
        let max_players: i32 = row.try_get("max_players").unwrap_or(32);

        let port_u16 = port.clamp(1, u16::MAX as i32) as u16;
        let addr_str = format!("{}:{}", address, port_u16);
        let sock: SocketAddr = match addr_str.parse() {
            Ok(a) => a,
            Err(_) => {
                warn!("Skipping server #{} with invalid address '{}'", id, addr_str);
                continue;
            }
        };

        let srv = Server::new(
            id,
            address,
            port_u16,
            name,
            rcon_pass,
            game,
            public_address,
            3,
            max_players.max(1) as usize,
        );
        servers.insert(sock, srv);
    }

    info!("Loaded {} servers from hlstats_Servers.", servers.len());
    servers
}
