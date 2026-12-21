use std::collections::HashMap;

use sqlx::{MySqlPool, Row};
use tracing::info;

/*
 * Direct port of scripts/HLstats_Game.pm.
 */

#[derive(Debug, Clone)]
pub struct WeaponInfo {
    pub name: String,
    pub modifier: f64,
}

#[derive(Debug, Clone)]
pub struct ActionInfo {
    pub id: i32,
    pub descr: String,
    pub reward_player: i32,
    pub reward_team: i32,
    pub team: String,
    pub paction: bool,
    pub ppaction: bool,
    pub taction: bool,
    pub waction: bool,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub game: String,
    pub weapons: HashMap<String, WeaponInfo>,
    pub actions: HashMap<String, ActionInfo>,
}

impl Game {
    pub async fn load(pool: &MySqlPool, game: &str) -> Result<Self, String> {
        if game.is_empty() {
            return Err("Game::load(): must specify game's game code".to_string());
        }

        let mut weapons = HashMap::new();
        let weapon_rows = sqlx::query(
            "SELECT code, name, modifier FROM hlstats_Weapons WHERE game = ?",
        )
        .bind(game)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to load weapons for {}: {}", game, e))?;

        for row in weapon_rows {
            let code: String = row.try_get("code").unwrap_or_default();
            let name: String = row.try_get("name").unwrap_or_default();
            let modifier: f64 = row.try_get("modifier").unwrap_or(1.0);
            weapons.insert(code, WeaponInfo { name, modifier });
        }

        let mut actions = HashMap::new();
        let action_rows = sqlx::query(
            "SELECT id, code, reward_player, reward_team, team, description, \
                    for_PlayerActions, for_PlayerPlayerActions, for_TeamActions, for_WorldActions \
             FROM hlstats_Actions WHERE game = ?",
        )
        .bind(game)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to load actions for {}: {}", game, e))?;

        for row in action_rows {
            let code: String = row.try_get("code").unwrap_or_default();
            let id: i32 = row.try_get("id").unwrap_or(0);
            let reward_player: i32 = row.try_get("reward_player").unwrap_or(0);
            let reward_team: i32 = row.try_get("reward_team").unwrap_or(0);
            let team: String = row.try_get("team").unwrap_or_default();
            let descr: String = row.try_get("description").unwrap_or_default();
            let paction: String = row.try_get("for_PlayerActions").unwrap_or_default();
            let ppaction: String = row.try_get("for_PlayerPlayerActions").unwrap_or_default();
            let taction: String = row.try_get("for_TeamActions").unwrap_or_default();
            let waction: String = row.try_get("for_WorldActions").unwrap_or_default();

            actions.insert(
                code,
                ActionInfo {
                    id,
                    descr,
                    reward_player,
                    reward_team,
                    team,
                    paction: paction == "1",
                    ppaction: ppaction == "1",
                    taction: taction == "1",
                    waction: waction == "1",
                },
            );
        }

        info!(
            "Created new game object {} ({} weapons, {} actions)",
            game,
            weapons.len(),
            actions.len()
        );

        Ok(Self {
            game: game.to_string(),
            weapons,
            actions,
        })
    }

    pub async fn get_total_players(&self, pool: &MySqlPool) -> Result<i64, sqlx::Error> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS cnt FROM hlstats_Players \
             WHERE game = ? AND hideranking = 0 AND kills >= 1",
        )
        .bind(&self.game)
        .fetch_one(pool)
        .await?;

        Ok(row.try_get::<i64, _>("cnt").unwrap_or(0))
    }
}
