pub mod dispatch;

use sqlx::{MySqlPool, Row};

/*
 * In-game chat command handlers (!rank, !top10, !top20, !next, !session,
 * !statsme, !weapons, !help). Returns formatted reply text to send back via
 * RCON or SwiftlyS2 UDP.
 */

pub async fn handle_chat_command(
    pool: &MySqlPool,
    game: &str,
    unique_id: &str,
    raw_message: &str,
) -> Option<String> {
    let trimmed = raw_message.trim();
    let cmd = trimmed
        .strip_prefix('!')
        .or_else(|| trimmed.strip_prefix('/'))
        .unwrap_or(trimmed)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();

    match cmd.as_str() {
        "rank" | "hlx_rank" => cmd_rank(pool, game, unique_id).await,
        "top10" | "hlx_top10" => cmd_top(pool, game, 10).await,
        "top20" | "hlx_top20" => cmd_top(pool, game, 20).await,
        "next" | "hlx_next" => cmd_next(pool, game, unique_id).await,
        "statsme" | "hlx_statsme" => cmd_rank(pool, game, unique_id).await,
        "accuracy" | "hlx_accuracy" => cmd_accuracy(pool, game, unique_id).await,
        "weapons" | "hlx_weapons" => cmd_weapons(pool, game, unique_id).await,
        "actions" | "hlx_actions" => cmd_actions(pool, game, unique_id).await,
        "maps" | "hlx_maps" => cmd_maps(pool, game).await,
        "hlx_hideranking" => cmd_toggle_hide_ranking(pool, game, unique_id).await,
        "help" | "cmds" | "hlx_help" => Some(
            "Commands: !rank, !top10, !top20, !next, !statsme, !accuracy, !weapons, !actions, !maps, !hlx_hideranking"
                .to_string(),
        ),
        _ => None,
    }
}

async fn cmd_rank(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let row = sqlx::query(
        "SELECT p.lastName, p.skill, p.kills, p.deaths, p.headshots \
         FROM hlstats_PlayerUniqueIds u \
         INNER JOIN hlstats_Players p ON p.playerId = u.playerId \
         WHERE u.uniqueId = ? AND u.game = ? LIMIT 1",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_optional(pool)
    .await
    .ok()??;

    let name: String = row.try_get("lastName").unwrap_or_default();
    let skill: i32 = row.try_get("skill").unwrap_or(1000);
    let kills: i32 = row.try_get("kills").unwrap_or(0);
    let deaths: i32 = row.try_get("deaths").unwrap_or(0);
    let headshots: i32 = row.try_get("headshots").unwrap_or(0);
    let kdr = if deaths > 0 {
        kills as f64 / deaths as f64
    } else {
        kills as f64
    };

    Some(format!(
        "{} | Points: {} | Kills: {} | Deaths: {} | HS: {} | K/D: {:.2}",
        name, skill, kills, deaths, headshots, kdr
    ))
}

async fn cmd_top(pool: &MySqlPool, game: &str, limit: i64) -> Option<String> {
    let rows = sqlx::query(
        "SELECT lastName, skill FROM hlstats_Players \
         WHERE game = ? AND hideranking = 0 AND kills >= 1 \
         ORDER BY skill DESC LIMIT ?",
    )
    .bind(game)
    .bind(limit.clamp(1, 20))
    .fetch_all(pool)
    .await
    .ok()?;

    if rows.is_empty() {
        return Some("No ranked players found yet.".to_string());
    }

    let mut lines = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let name: String = row.try_get("lastName").unwrap_or_default();
        let skill: i32 = row.try_get("skill").unwrap_or(1000);
        lines.push(format!("{}. {} ({})", idx + 1, name, skill));
    }

    Some(lines.join(" | "))
}

async fn cmd_next(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let current = sqlx::query(
        "SELECT p.skill FROM hlstats_PlayerUniqueIds u \
         INNER JOIN hlstats_Players p ON p.playerId = u.playerId \
         WHERE u.uniqueId = ? AND u.game = ? LIMIT 1",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_optional(pool)
    .await
    .ok()??;

    let my_skill: i32 = current.try_get("skill").unwrap_or(1000);
    let next_row = sqlx::query(
        "SELECT lastName, skill FROM hlstats_Players \
         WHERE game = ? AND hideranking = 0 AND skill > ? \
         ORDER BY skill ASC LIMIT 1",
    )
    .bind(game)
    .bind(my_skill)
    .fetch_optional(pool)
    .await
    .ok()??;

    let next_name: String = next_row.try_get("lastName").unwrap_or_default();
    let next_skill: i32 = next_row.try_get("skill").unwrap_or(my_skill);
    let diff = (next_skill - my_skill).max(0);

    Some(format!(
        "Next: {} ({} pts, +{} pts needed)",
        next_name, next_skill, diff
    ))
}

async fn cmd_accuracy(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let row = sqlx::query(
        "SELECT p.shots, p.hits, p.headshots, p.kills \
         FROM hlstats_PlayerUniqueIds u \
         INNER JOIN hlstats_Players p ON p.playerId = u.playerId \
         WHERE u.uniqueId = ? AND u.game = ? LIMIT 1",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_optional(pool)
    .await
    .ok()??;

    let shots: i32 = row.try_get("shots").unwrap_or(0);
    let hits: i32 = row.try_get("hits").unwrap_or(0);
    let hs: i32 = row.try_get("headshots").unwrap_or(0);
    let kills: i32 = row.try_get("kills").unwrap_or(0);
    let acc = if shots > 0 {
        (hits as f64 / shots as f64) * 100.0
    } else {
        0.0
    };
    let hs_pct = if kills > 0 {
        (hs as f64 / kills as f64) * 100.0
    } else {
        0.0
    };

    Some(format!(
        "Accuracy: {:.1}% ({}/{} hits) | HS: {:.1}%",
        acc, hits, shots, hs_pct
    ))
}

async fn cmd_weapons(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let rows = sqlx::query(
        "SELECT f.weapon, COUNT(*) AS cnt \
         FROM hlstats_Events_Frags f \
         INNER JOIN hlstats_PlayerUniqueIds u ON u.playerId = f.killerId \
         WHERE u.uniqueId = ? AND u.game = ? \
         GROUP BY f.weapon ORDER BY cnt DESC LIMIT 5",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_all(pool)
    .await
    .ok()?;

    if rows.is_empty() {
        return Some("No weapon kills recorded yet.".to_string());
    }

    let list: Vec<String> = rows
        .iter()
        .map(|r| {
            let w: String = r.try_get("weapon").unwrap_or_default();
            let c: i64 = r.try_get("cnt").unwrap_or(0);
            format!("{}: {}", w, c)
        })
        .collect();
    Some(format!("Top Weapons: {}", list.join(" | ")))
}

async fn cmd_actions(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let rows = sqlx::query(
        "SELECT a.description, COUNT(*) AS cnt \
         FROM hlstats_Events_PlayerActions pa \
         INNER JOIN hlstats_Actions a ON a.id = pa.actionId \
         INNER JOIN hlstats_PlayerUniqueIds u ON u.playerId = pa.playerId \
         WHERE u.uniqueId = ? AND u.game = ? \
         GROUP BY a.id, a.description ORDER BY cnt DESC LIMIT 5",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_all(pool)
    .await
    .ok()?;

    if rows.is_empty() {
        return Some("No actions recorded yet.".to_string());
    }

    let list: Vec<String> = rows
        .iter()
        .map(|r| {
            let d: String = r.try_get("description").unwrap_or_default();
            let c: i64 = r.try_get("cnt").unwrap_or(0);
            format!("{}: {}", d, c)
        })
        .collect();
    Some(format!("Top Actions: {}", list.join(" | ")))
}

async fn cmd_maps(pool: &MySqlPool, game: &str) -> Option<String> {
    let rows = sqlx::query(
        "SELECT act_map, act_players, max_players FROM hlstats_Servers \
         WHERE game = ? ORDER BY serverId LIMIT 5",
    )
    .bind(game)
    .fetch_all(pool)
    .await
    .ok()?;

    if rows.is_empty() {
        return Some("No servers found.".to_string());
    }

    let list: Vec<String> = rows
        .iter()
        .map(|r| {
            let m: String = r.try_get("act_map").unwrap_or_default();
            let a: i32 = r.try_get("act_players").unwrap_or(0);
            let max: i32 = r.try_get("max_players").unwrap_or(0);
            format!("{} ({}/{})", m, a, max)
        })
        .collect();
    Some(format!("Maps: {}", list.join(" | ")))
}

async fn cmd_toggle_hide_ranking(pool: &MySqlPool, game: &str, unique_id: &str) -> Option<String> {
    let row = sqlx::query(
        "SELECT p.playerId, p.hideranking \
         FROM hlstats_PlayerUniqueIds u \
         INNER JOIN hlstats_Players p ON p.playerId = u.playerId \
         WHERE u.uniqueId = ? AND u.game = ? LIMIT 1",
    )
    .bind(unique_id)
    .bind(game)
    .fetch_optional(pool)
    .await
    .ok()??;

    let player_id: i32 = row.try_get("playerId").unwrap_or(0);
    let current: i8 = row.try_get("hideranking").unwrap_or(0);
    let next = if current == 0 { 1i8 } else { 0i8 };

    let _ = sqlx::query("UPDATE hlstats_Players SET hideranking = ? WHERE playerId = ?")
        .bind(next)
        .bind(player_id)
        .execute(pool)
        .await;

    Some(if next == 1 {
        "Your ranking is now hidden.".to_string()
    } else {
        "Your ranking is now visible.".to_string()
    })
}
