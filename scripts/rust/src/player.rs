use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::{MySqlPool, Row};

/*
 * Direct Rust port of scripts/HLstats_Player.pm core state and DB persistence.
 */

#[derive(Debug, Clone)]
pub struct Player {
    pub userid: u32,
    pub server: String,
    pub server_id: i32,
    pub name: String,
    pub uniqueid: String,
    pub plain_uniqueid: String,
    pub address: String,
    pub cli_port: String,
    pub ping: i32,
    pub connect_time: u64,
    pub last_update: u64,
    pub last_update_skill: u64,
    pub day_skill_change: i32,

    pub city: String,
    pub state: String,
    pub country: String,
    pub flag: String,
    pub lat: Option<f64>,
    pub lng: Option<f64>,

    pub playerid: i32,
    pub clan: i32,
    pub kills: i32,
    pub total_kills: i32,
    pub deaths: i32,
    pub suicides: i32,
    pub skill: i32,
    pub game: String,
    pub team: String,
    pub role: String,
    pub timestamp: u64,
    pub headshots: i32,
    pub shots: i32,
    pub hits: i32,
    pub teamkills: i32,
    pub kill_streak: i32,
    pub death_streak: i32,

    pub auto_command: String,
    pub auto_type: String,
    pub auto_time: u64,
    pub auto_time_count: u32,

    pub session_skill: i32,
    pub session_kills: i32,
    pub session_deaths: i32,
    pub session_suicides: i32,
    pub session_headshots: i32,
    pub session_shots: i32,
    pub session_hits: i32,
    pub session_start_pos: i32,

    pub map_kills: i32,
    pub map_deaths: i32,
    pub map_suicides: i32,
    pub map_headshots: i32,
    pub map_shots: i32,
    pub map_hits: i32,
    pub is_dead: bool,
    pub has_bomb: bool,

    pub is_banned: bool,
    pub is_bot: bool,

    pub display_events: bool,
    pub display_chat: bool,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Player {
    pub fn new(server: impl Into<String>, server_id: i32, game: impl Into<String>, userid: u32, name: impl Into<String>, uniqueid: impl Into<String>) -> Self {
        let now = unix_now();
        let uid = uniqueid.into();
        let is_bot = uid == "BOT" || uid.starts_with("BOT:");
        Self {
            userid,
            server: server.into(),
            server_id,
            name: name.into(),
            plain_uniqueid: uid.clone(),
            uniqueid: uid,
            address: String::new(),
            cli_port: String::new(),
            ping: 0,
            connect_time: now,
            last_update: 0,
            last_update_skill: 0,
            day_skill_change: 0,
            city: String::new(),
            state: String::new(),
            country: String::new(),
            flag: String::new(),
            lat: None,
            lng: None,
            playerid: 0,
            clan: 0,
            kills: 0,
            total_kills: 0,
            deaths: 0,
            suicides: 0,
            skill: 1000,
            game: game.into(),
            team: String::new(),
            role: String::new(),
            timestamp: now,
            headshots: 0,
            shots: 0,
            hits: 0,
            teamkills: 0,
            kill_streak: 0,
            death_streak: 0,
            auto_command: String::new(),
            auto_type: String::new(),
            auto_time: 0,
            auto_time_count: 0,
            session_skill: 0,
            session_kills: 0,
            session_deaths: 0,
            session_suicides: 0,
            session_headshots: 0,
            session_shots: 0,
            session_hits: 0,
            session_start_pos: -1,
            map_kills: 0,
            map_deaths: 0,
            map_suicides: 0,
            map_headshots: 0,
            map_shots: 0,
            map_hits: 0,
            is_dead: false,
            has_bomb: false,
            is_banned: false,
            is_bot,
            display_events: true,
            display_chat: true,
        }
    }

    pub fn reset_map_stats(&mut self) {
        self.map_kills = 0;
        self.map_deaths = 0;
        self.map_suicides = 0;
        self.map_headshots = 0;
        self.map_shots = 0;
        self.map_hits = 0;
    }

    pub fn record_kill(&mut self, headshot: bool) {
        self.kills += 1;
        self.total_kills += 1;
        self.session_kills += 1;
        self.map_kills += 1;
        self.kill_streak += 1;
        self.death_streak = 0;
        if headshot {
            self.headshots += 1;
            self.session_headshots += 1;
            self.map_headshots += 1;
        }
        self.timestamp = unix_now();
    }

    pub fn record_death(&mut self) {
        self.deaths += 1;
        self.session_deaths += 1;
        self.map_deaths += 1;
        self.death_streak += 1;
        self.kill_streak = 0;
        self.is_dead = true;
        self.timestamp = unix_now();
    }

    pub fn record_suicide(&mut self) {
        self.suicides += 1;
        self.deaths += 1;
        self.session_suicides += 1;
        self.session_deaths += 1;
        self.map_suicides += 1;
        self.map_deaths += 1;
        self.is_dead = true;
        self.timestamp = unix_now();
    }

    /*
     * Look up an existing player ID from hlstats_PlayerUniqueIds and hydrate core counters.
     * If not found, create a new row in hlstats_Players and hlstats_PlayerUniqueIds.
     */
    pub async fn load_or_create_in_db(&mut self, pool: &MySqlPool) -> Result<bool, sqlx::Error> {
        if self.load_from_db(pool).await? {
            return Ok(true);
        }
        if self.uniqueid.is_empty() || self.is_bot {
            return Ok(false);
        }

        let now = unix_now() as i64;
        let res = sqlx::query(
            "INSERT INTO hlstats_Players (lastName, game, skill, createdate, last_event) \
             VALUES (?, ?, 1000, ?, ?)",
        )
        .bind(&self.name)
        .bind(&self.game)
        .bind(now)
        .bind(now)
        .execute(pool)
        .await?;

        let new_id = res.last_insert_id() as i32;
        if new_id > 0 {
            sqlx::query(
                "INSERT INTO hlstats_PlayerUniqueIds (playerId, uniqueId, game) \
                 VALUES (?, ?, ?)",
            )
            .bind(new_id)
            .bind(&self.uniqueid)
            .bind(&self.game)
            .execute(pool)
            .await?;

            self.playerid = new_id;
            self.skill = 1000;
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn load_from_db(&mut self, pool: &MySqlPool) -> Result<bool, sqlx::Error> {
        let row = sqlx::query(
            "SELECT p.playerId, p.clan, p.kills, p.deaths, p.suicides, p.skill, \
                    p.headshots, p.shots, p.hits, p.teamkills, p.last_event \
             FROM hlstats_PlayerUniqueIds u \
             INNER JOIN hlstats_Players p ON p.playerId = u.playerId \
             WHERE u.uniqueId = ? AND u.game = ? LIMIT 1",
        )
        .bind(&self.uniqueid)
        .bind(&self.game)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = row {
            self.playerid = r.try_get("playerId").unwrap_or(0);
            self.clan = r.try_get("clan").unwrap_or(0);
            self.total_kills = r.try_get("kills").unwrap_or(0);
            self.skill = r.try_get("skill").unwrap_or(1000);
            return Ok(true);
        }
        Ok(false)
    }

    /*
     * Persist accumulated delta counters to hlstats_Players and reset pending deltas.
     */
    pub async fn update_db(&mut self, pool: &MySqlPool) -> Result<(), sqlx::Error> {
        if self.playerid <= 0 {
            return Ok(());
        }

        let now = unix_now();
        sqlx::query(
            "UPDATE hlstats_Players SET \
                lastName = ?, \
                kills = kills + ?, \
                deaths = deaths + ?, \
                suicides = suicides + ?, \
                headshots = headshots + ?, \
                shots = shots + ?, \
                hits = hits + ?, \
                teamkills = teamkills + ?, \
                skill = ?, \
                last_event = ? \
             WHERE playerId = ?",
        )
        .bind(&self.name)
        .bind(self.kills)
        .bind(self.deaths)
        .bind(self.suicides)
        .bind(self.headshots)
        .bind(self.shots)
        .bind(self.hits)
        .bind(self.teamkills)
        .bind(self.skill)
        .bind(now as i64)
        .bind(self.playerid)
        .execute(pool)
        .await?;

        self.kills = 0;
        self.deaths = 0;
        self.suicides = 0;
        self.headshots = 0;
        self.shots = 0;
        self.hits = 0;
        self.teamkills = 0;
        self.last_update = now;
        Ok(())
    }
}
