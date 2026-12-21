use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sqlx::{MySqlPool, Row};

use crate::game_constants::GameType;
use crate::player::Player;

/*
 * Direct Rust port of scripts/HLstats_Server.pm core state, player tracking,
 * and 5-second cached game player counts.
 */

#[derive(Debug, Clone)]
pub struct PlayerCountCacheEntry {
    pub count: i64,
    pub updated_at: Instant,
}

#[derive(Debug)]
pub struct Server {
    pub id: i32,
    pub address: String,
    pub port: u16,
    pub plugin_port: u16,
    pub game: String,
    pub game_type: GameType,
    pub rcon_pass: String,
    pub game_engine: i32,
    pub name: String,
    pub auto_ban: bool,
    pub contact: String,
    pub hlstats_url: String,
    pub public_address: String,

    pub last_event: u64,
    pub last_check: u64,
    pub lines: u64,
    pub map: String,
    pub num_players: usize,
    pub num_trackable_players: usize,
    pub min_players: usize,
    pub max_players: usize,
    pub difficulty: i32,

    pub players_total: i32,
    pub rounds: i32,
    pub kills: i32,
    pub suicides: i32,
    pub headshots: i32,
    pub ct_shots: i32,
    pub ct_hits: i32,
    pub ts_shots: i32,
    pub ts_hits: i32,
    pub bombs_planted: i32,
    pub bombs_defused: i32,
    pub ct_wins: i32,
    pub ts_wins: i32,
    pub map_started: u64,
    pub map_changes: i32,
    pub map_rounds: i32,
    pub map_ct_wins: i32,
    pub map_ts_wins: i32,
    pub map_ct_shots: i32,
    pub map_ct_hits: i32,
    pub map_ts_shots: i32,
    pub map_ts_hits: i32,

    pub ba_enabled: bool,
    pub ba_ct_wins: i32,
    pub ba_ts_wins: i32,

    pub srv_players: HashMap<String, Player>,
    player_count_cache: HashMap<String, PlayerCountCacheEntry>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Server {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: i32,
        address: impl Into<String>,
        port: u16,
        name: impl Into<String>,
        rcon_pass: impl Into<String>,
        game: impl Into<String>,
        public_address: impl Into<String>,
        game_engine: i32,
        max_players: usize,
    ) -> Self {
        let game_str = game.into();
        let game_type = GameType::from_gamecode(&game_str);
        Self {
            id,
            address: address.into(),
            port,
            plugin_port: port.saturating_add(1),
            game: game_str,
            game_type,
            rcon_pass: rcon_pass.into(),
            game_engine,
            name: name.into(),
            auto_ban: false,
            contact: String::new(),
            hlstats_url: String::new(),
            public_address: public_address.into(),
            last_event: 0,
            last_check: 0,
            lines: 0,
            map: String::new(),
            num_players: 0,
            num_trackable_players: 0,
            min_players: 6,
            max_players,
            difficulty: 0,
            players_total: 0,
            rounds: 0,
            kills: 0,
            suicides: 0,
            headshots: 0,
            ct_shots: 0,
            ct_hits: 0,
            ts_shots: 0,
            ts_hits: 0,
            bombs_planted: 0,
            bombs_defused: 0,
            ct_wins: 0,
            ts_wins: 0,
            map_started: unix_now(),
            map_changes: 0,
            map_rounds: 0,
            map_ct_wins: 0,
            map_ts_wins: 0,
            map_ct_shots: 0,
            map_ct_hits: 0,
            map_ts_shots: 0,
            map_ts_hits: 0,
            ba_enabled: false,
            ba_ct_wins: 0,
            ba_ts_wins: 0,
            srv_players: HashMap::new(),
            player_count_cache: HashMap::new(),
        }
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.address, self.port)
    }

    pub fn on_map_change(&mut self, new_map: impl Into<String>) {
        self.map = new_map.into();
        self.map_started = unix_now();
        self.map_changes += 1;
        self.map_rounds = 0;
        self.map_ct_wins = 0;
        self.map_ts_wins = 0;
        self.map_ct_shots = 0;
        self.map_ct_hits = 0;
        self.map_ts_shots = 0;
        self.map_ts_hits = 0;
        for player in self.srv_players.values_mut() {
            player.reset_map_stats();
        }
    }

    /*
     * Cached player count per game with a 5-second TTL to match HLstats_Server.pm.
     */
    pub async fn get_player_count(&mut self, pool: &MySqlPool) -> Result<i64, sqlx::Error> {
        let ttl = Duration::from_secs(5);
        if let Some(entry) = self.player_count_cache.get(&self.game) {
            if entry.updated_at.elapsed() < ttl {
                return Ok(entry.count);
            }
        }

        let row = sqlx::query(
            "SELECT COUNT(*) AS cnt FROM hlstats_Players \
             WHERE game = ? AND hideranking = 0 AND kills >= 1",
        )
        .bind(&self.game)
        .fetch_one(pool)
        .await?;
        let count: i64 = row.try_get("cnt").unwrap_or(0);

        self.player_count_cache.insert(
            self.game.clone(),
            PlayerCountCacheEntry {
                count,
                updated_at: Instant::now(),
            },
        );

        Ok(count)
    }

    /*
     * Flush server counters and active players to MySQL.
     */
    pub async fn flush_db(&mut self, pool: &MySqlPool) -> Result<(), sqlx::Error> {
        let now = unix_now() as i64;
        sqlx::query(
            "UPDATE hlstats_Servers SET \
                kills = kills + ?, \
                suicides = suicides + ?, \
                headshots = headshots + ?, \
                rounds = rounds + ?, \
                act_map = ?, \
                act_players = ?, \
                last_event = ? \
             WHERE serverId = ?",
        )
        .bind(self.kills)
        .bind(self.suicides)
        .bind(self.headshots)
        .bind(self.rounds)
        .bind(&self.map)
        .bind(self.srv_players.len() as i32)
        .bind(now)
        .bind(self.id)
        .execute(pool)
        .await?;

        self.kills = 0;
        self.suicides = 0;
        self.headshots = 0;
        self.rounds = 0;

        for player in self.srv_players.values_mut() {
            player.update_db(pool).await?;
        }

        Ok(())
    }
}
