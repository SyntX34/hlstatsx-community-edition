/*
 * Fast, allocation-light parser for HLDS / Source / CS2 UDP log lines.
 *
 * Avoids chained regex backtracking by scanning directly with string slices.
 */

#[derive(Debug, Clone)]
pub struct PlayerRef<'a> {
    pub name: &'a str,
    pub user_id: u32,
    pub unique_id: &'a str,
    pub team: &'a str,
}

#[derive(Debug, Clone)]
pub enum LogEvent<'a> {
    Kill {
        attacker: PlayerRef<'a>,
        victim: PlayerRef<'a>,
        weapon: &'a str,
        headshot: bool,
    },
    Suicide {
        player: PlayerRef<'a>,
        weapon: &'a str,
    },
    Connected {
        player: PlayerRef<'a>,
        address: &'a str,
    },
    Disconnected {
        player: PlayerRef<'a>,
        reason: &'a str,
    },
    Chat {
        player: PlayerRef<'a>,
        team_only: bool,
        message: &'a str,
    },
    TriggeredAction {
        player: PlayerRef<'a>,
        action: &'a str,
    },
    TeamChange {
        player: PlayerRef<'a>,
        team: &'a str,
    },
    RoleChange {
        player: PlayerRef<'a>,
        role: &'a str,
    },
    WeaponStats {
        player: PlayerRef<'a>,
        weapon: &'a str,
        shots: i32,
        hits: i32,
    },
    WorldTrigger {
        action: &'a str,
    },
    MapStart {
        map: &'a str,
    },
    Raw {
        line: &'a str,
    },
}

/*
 * Strip the standard Source UDP log prefix ("RL MM/DD/YYYY - HH:MM:SS: " or "L ...: ").
 */
pub fn strip_udp_header(packet: &[u8]) -> Option<&str> {
    if packet.len() < 5 {
        return None;
    }
    /* Standard HLDS/Source packet starts with 4 x 0xFF header bytes. */
    let payload = if packet.starts_with(&[0xFF, 0xFF, 0xFF, 0xFF]) {
        &packet[4..]
    } else {
        packet
    };

    let s = std::str::from_utf8(payload).ok()?;
    let trimmed = s.trim_end_matches(|c| c == '\0' || c == '\r' || c == '\n');

    if let Some(rest) = trimmed.strip_prefix("RL ") {
        return rest.split_once(": ").map(|(_, body)| body);
    }
    if let Some(rest) = trimmed.strip_prefix("L ") {
        return rest.split_once(": ").map(|(_, body)| body);
    }
    if let Some(rest) = trimmed.strip_prefix('S') {
        if let Some((_, body)) = rest.split_once("L ") {
            return body.split_once(": ").map(|(_, b)| b);
        }
    }
    Some(trimmed)
}

/*
 * Parse a player token formatted as: "Name<userid><steamid><team>"
 * Returns the parsed PlayerRef and the remaining slice after the closing quote.
 */
fn parse_player_token(s: &str) -> Option<(PlayerRef<'_>, &str)> {
    let s = s.strip_prefix('"')?;
    let end_quote = s.find('"')?;
    let inner = &s[..end_quote];
    let rest = &s[end_quote + 1..];

    let (before_team, team) = inner.rsplit_once('<')?;
    let team = team.strip_suffix('>')?;

    let (before_uid, unique_id) = before_team.rsplit_once('<')?;
    let unique_id = unique_id.strip_suffix('>')?;

    let (name, user_id_str) = before_uid.rsplit_once('<')?;
    let user_id_str = user_id_str.strip_suffix('>')?;
    let user_id = user_id_str.parse::<u32>().unwrap_or(0);

    Some((
        PlayerRef {
            name,
            user_id,
            unique_id,
            team,
        },
        rest,
    ))
}

/*
 * Extract weapon, shots, and hits from a Source/CS2 weaponstats log line.
 */
fn parse_weaponstats_tail(tail: &str) -> (Option<&str>, i32, i32) {
    let extract = |key: &str| -> Option<&str> {
        let pos = tail.find(key)?;
        let rest = &tail[pos + key.len()..];
        let rest = rest.strip_prefix(" \"")?;
        let end = rest.find('"')?;
        Some(&rest[..end])
    };
    let weapon = extract("(weapon");
    let shots = extract("(shots").and_then(|s| s.parse().ok()).unwrap_or(0);
    let hits = extract("(hits").and_then(|s| s.parse().ok()).unwrap_or(0);
    (weapon, shots, hits)
}

/*
 * Parse the body of a single Source / CS2 log line into a typed LogEvent.
 */
pub fn parse_log_line(line: &str) -> LogEvent<'_> {
    if let Some(rest) = line.strip_prefix("World triggered \"") {
        if let Some(end) = rest.find('"') {
            return LogEvent::WorldTrigger {
                action: &rest[..end],
            };
        }
    }

    if let Some(rest) = line.strip_prefix("Started map \"") {
        if let Some(end) = rest.find('"') {
            return LogEvent::MapStart { map: &rest[..end] };
        }
    }

    if let Some((player, rest)) = parse_player_token(line) {
        let rest = rest.trim_start();

        if let Some(after) = rest.strip_prefix("killed ") {
            if let Some((victim, tail)) = parse_player_token(after) {
                let tail = tail.trim_start();
                if let Some(w_rest) = tail.strip_prefix("with \"") {
                    if let Some(w_end) = w_rest.find('"') {
                        let weapon = &w_rest[..w_end];
                        let headshot = w_rest[w_end + 1..].contains("(headshot)");
                        return LogEvent::Kill {
                            attacker: player,
                            victim,
                            weapon,
                            headshot,
                        };
                    }
                }
            }
        } else if let Some(after) = rest.strip_prefix("committed suicide with \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::Suicide {
                    player,
                    weapon: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("connected, address \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::Connected {
                    player,
                    address: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("disconnected (reason \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::Disconnected {
                    player,
                    reason: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("say_team \"") {
            if let Some(end) = after.rfind('"') {
                return LogEvent::Chat {
                    player,
                    team_only: true,
                    message: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("say \"") {
            if let Some(end) = after.rfind('"') {
                return LogEvent::Chat {
                    player,
                    team_only: false,
                    message: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("joined team \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::TeamChange {
                    player,
                    team: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("changed role to \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::RoleChange {
                    player,
                    role: &after[..end],
                };
            }
        } else if let Some(after) = rest.strip_prefix("triggered \"weaponstats\"") {
            if let (Some(weapon), shots, hits) = parse_weaponstats_tail(after) {
                return LogEvent::WeaponStats {
                    player,
                    weapon,
                    shots,
                    hits,
                };
            }
        } else if let Some(after) = rest.strip_prefix("triggered \"") {
            if let Some(end) = after.find('"') {
                return LogEvent::TriggeredAction {
                    player,
                    action: &after[..end],
                };
            }
        }
    }

    LogEvent::Raw { line }
}
