use std::net::SocketAddr;

use tracing::{debug, info};

use crate::db::{now_timestamp, DbEvent};
use crate::parser::LogEvent;
use crate::player::Player;
use crate::server::Server;
use crate::utils::{calc_skill_change, normalize_uniqueid, sanitize_text};

/*
 * Event dispatcher modeled on scripts/HLstats_EventHandlers.plib.
 * Mutates in-memory Server/Player state and emits batched DbEvent records.
 */

const SKILL_MAX_CHANGE: i32 = 25;
const SKILL_MIN_CHANGE: i32 = 2;
const SKILL_RATIO_CAP: f64 = 4.0;

pub fn handle_event(server_addr: SocketAddr, server: Option<&mut Server>, event: LogEvent<'_>) -> Option<DbEvent> {
    let ts = now_timestamp();

    match event {
        LogEvent::Kill {
            attacker,
            victim,
            weapon,
            headshot,
        } => {
            let a_uid = normalize_uniqueid(attacker.unique_id);
            let v_uid = normalize_uniqueid(victim.unique_id);

            if let Some(srv) = server {
                srv.kills += 1;
                if headshot {
                    srv.headshots += 1;
                }

                let killer_skill = srv.srv_players.get(&a_uid).map(|p| p.skill).unwrap_or(1000);
                let victim_skill = srv.srv_players.get(&v_uid).map(|p| p.skill).unwrap_or(1000);
                let (k_delta, v_delta) = calc_skill_change(
                    killer_skill,
                    victim_skill,
                    1.0,
                    SKILL_MAX_CHANGE,
                    SKILL_MIN_CHANGE,
                    SKILL_RATIO_CAP,
                );

                let same_team = !attacker.team.is_empty() && attacker.team == victim.team;
                if same_team {
                    if let Some(k) = srv.srv_players.get_mut(&a_uid) {
                        k.teamkills += 1;
                        k.team = attacker.team.to_string();
                    }
                    if let Some(v) = srv.srv_players.get_mut(&v_uid) {
                        v.record_death();
                        v.team = victim.team.to_string();
                    }
                } else {
                    if let Some(k) = srv.srv_players.get_mut(&a_uid) {
                        k.record_kill(headshot);
                        k.skill = (k.skill + k_delta).max(1);
                        k.team = attacker.team.to_string();
                    }
                    if let Some(v) = srv.srv_players.get_mut(&v_uid) {
                        v.record_death();
                        v.skill = (v.skill + v_delta).max(1);
                        v.team = victim.team.to_string();
                    }
                }
            }

            debug!(
                "Kill: {} -> {} ({}{})",
                attacker.name,
                victim.name,
                weapon,
                if headshot { " HS" } else { "" }
            );
            Some(DbEvent::Frag {
                server_addr,
                attacker_uid: a_uid,
                victim_uid: v_uid,
                weapon: weapon.to_string(),
                headshot,
                event_time: ts,
            })
        }
        LogEvent::Suicide { player, weapon } => {
            let uid = normalize_uniqueid(player.unique_id);
            debug!("Suicide: {} ({})", player.name, weapon);
            if let Some(srv) = server {
                srv.suicides += 1;
                if let Some(p) = srv.srv_players.get_mut(&uid) {
                    p.record_suicide();
                }
            }
            None
        }
        LogEvent::Chat {
            player,
            team_only,
            message,
        } => {
            let clean_msg = sanitize_text(message, 255);
            debug!("Chat [{}]: {}", player.name, clean_msg);
            Some(DbEvent::Chat {
                server_addr,
                player_uid: normalize_uniqueid(player.unique_id),
                team_only,
                message: clean_msg,
                event_time: ts,
            })
        }
        LogEvent::TeamChange { player, team } => {
            let uid = normalize_uniqueid(player.unique_id);
            debug!("Team change [{}]: {}", player.name, team);
            if let Some(srv) = server {
                if let Some(p) = srv.srv_players.get_mut(&uid) {
                    p.team = team.to_string();
                }
            }
            None
        }
        LogEvent::RoleChange { player, role } => {
            let uid = normalize_uniqueid(player.unique_id);
            debug!("Role change [{}]: {}", player.name, role);
            if let Some(srv) = server {
                if let Some(p) = srv.srv_players.get_mut(&uid) {
                    p.role = role.to_string();
                }
            }
            None
        }
        LogEvent::WeaponStats {
            player,
            weapon: _,
            shots,
            hits,
        } => {
            let uid = normalize_uniqueid(player.unique_id);
            if let Some(srv) = server {
                if player.team.eq_ignore_ascii_case("CT") {
                    srv.ct_shots += shots;
                    srv.ct_hits += hits;
                    srv.map_ct_shots += shots;
                    srv.map_ct_hits += hits;
                } else {
                    srv.ts_shots += shots;
                    srv.ts_hits += hits;
                    srv.map_ts_shots += shots;
                    srv.map_ts_hits += hits;
                }
                if let Some(p) = srv.srv_players.get_mut(&uid) {
                    p.shots += shots;
                    p.hits += hits;
                    p.session_shots += shots;
                    p.session_hits += hits;
                    p.map_shots += shots;
                    p.map_hits += hits;
                }
            }
            None
        }
        LogEvent::TriggeredAction { player, action } => {
            debug!("Action [{}]: {}", player.name, action);
            Some(DbEvent::PlayerAction {
                server_addr,
                player_uid: normalize_uniqueid(player.unique_id),
                action: action.to_string(),
                event_time: ts,
            })
        }
        LogEvent::MapStart { map } => {
            info!("Map changed on {}: {}", server_addr, map);
            if let Some(srv) = server {
                srv.on_map_change(map);
            }
            Some(DbEvent::ServerMap {
                server_addr,
                map: map.to_string(),
            })
        }
        LogEvent::Connected { player, address } => {
            let uid = normalize_uniqueid(player.unique_id);
            debug!("Connected: {} ({}) from {}", player.name, uid, address);
            if let Some(srv) = server {
                let mut p = Player::new(
                    srv.key(),
                    srv.id,
                    srv.game.clone(),
                    player.user_id,
                    sanitize_text(player.name, 64),
                    uid.clone(),
                );
                p.address = address.to_string();
                p.team = player.team.to_string();
                srv.srv_players.insert(uid, p);
                srv.num_players = srv.srv_players.len();
            }
            None
        }
        LogEvent::Disconnected { player, reason } => {
            let uid = normalize_uniqueid(player.unique_id);
            debug!("Disconnected: {} ({})", player.name, reason);
            if let Some(srv) = server {
                srv.srv_players.remove(&uid);
                srv.num_players = srv.srv_players.len();
            }
            None
        }
        LogEvent::WorldTrigger { action } => {
            debug!("World triggered: {}", action);
            if let Some(srv) = server {
                if action == "Round_End" {
                    srv.rounds += 1;
                    srv.map_rounds += 1;
                }
            }
            None
        }
        LogEvent::Raw { line } => {
            debug!("Unhandled log line: {}", line);
            None
        }
    }
}
