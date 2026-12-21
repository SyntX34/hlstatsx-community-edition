/*
 * Common helpers ported from scripts/HLstats.plib.
 */

use std::time::{SystemTime, UNIX_EPOCH};

pub fn unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/*
 * Normalize SteamID formats used across HL1, Source, and CS2.
 */
pub fn normalize_uniqueid(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("BOT") || trimmed.starts_with("BOT:") {
        return "BOT".to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("STEAM_") {
        return format!("STEAM_{}", rest);
    }
    trimmed.to_string()
}

/*
 * Compute HLstatsX skill delta for a kill using the standard Elo-style formula
 * from scripts/HLstats_EventHandlers.plib.
 */
pub fn calc_skill_change(
    killer_skill: i32,
    victim_skill: i32,
    weapon_modifier: f64,
    skill_max_change: i32,
    skill_min_change: i32,
    skill_ratio_cap: f64,
) -> (i32, i32) {
    let k = killer_skill.max(1) as f64;
    let v = victim_skill.max(1) as f64;

    let mut ratio = v / k;
    if skill_ratio_cap > 0.0 && ratio > skill_ratio_cap {
        ratio = skill_ratio_cap;
    }

    let raw = (ratio * 5.0 * weapon_modifier).round() as i32;
    let delta = raw.clamp(skill_min_change, skill_max_change);
    (delta, -delta)
}

/*
 * Strip HLDS/Source control characters and trim excess whitespace for chat/names.
 */
pub fn sanitize_text(input: &str, max_len: usize) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .take(max_len)
        .collect();
    cleaned.trim().to_string()
}
