#[allow(dead_code)]
mod admin;
#[allow(dead_code)]
mod balancer;
#[allow(dead_code)]
mod commands;
mod config;
mod db;
mod event_handlers;
#[allow(dead_code)]
mod game;
#[allow(dead_code)]
mod game_constants;
#[allow(dead_code)]
mod geoip;
mod loader;
mod parser;
#[allow(dead_code)]
mod player;
#[allow(dead_code)]
mod rcon;
#[allow(dead_code)]
mod server;
#[allow(dead_code)]
mod utils;

use std::env;
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::interval;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use config::Config;
use db::{Database, DbEvent};
use event_handlers::handle_event;
use parser::{parse_log_line, strip_udp_header};

fn parse_config_path() -> String {
    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if (args[i] == "--config" || args[i] == "-c") && i + 1 < args.len() {
            return args[i + 1].clone();
        }
        i += 1;
    }
    "hlstats.conf".to_string()
}

#[tokio::main]
async fn main() {
    let config_path = parse_config_path();
    let cfg = match Config::from_file(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Configuration error: {}", e);
            std::process::exit(1);
        }
    };

    let level = match cfg.debug_level {
        0 => "warn",
        1 => "info",
        _ => "debug",
    };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level)),
        )
        .init();

    info!(
        "HLstatsX:CE Rust daemon v{} starting (config={})",
        env!("CARGO_PKG_VERSION"),
        config_path
    );

    let db = match Database::connect(&cfg).await {
        Ok(d) => d,
        Err(e) => {
            error!("Failed to connect to MySQL: {}", e);
            std::process::exit(1);
        }
    };

    let _options = loader::load_options(db.pool()).await;
    let _games = loader::load_games(db.pool()).await;
    let mut servers = loader::load_servers(db.pool()).await;
    let cmd_pool = db.pool().clone();

    let bind_addr = cfg.bind_addr();
    let socket = match UdpSocket::bind(&bind_addr).await {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to bind UDP socket {}: {}", bind_addr, e);
            std::process::exit(1);
        }
    };
    info!("Listening for game server logs on udp://{}", bind_addr);

    /*
     * Bounded channel provides backpressure so bursty 40+ player events cannot
     * exhaust memory or starve the UDP reader task.
     */
    let (tx, mut rx) = mpsc::channel::<DbEvent>(4096);
    let batch_size = cfg.event_queue_size.max(1);
    let flush_ms = cfg.flush_interval_ms.max(50);

    let writer_handle = tokio::spawn(async move {
        let mut buffer = Vec::with_capacity(batch_size);
        let mut ticker = interval(Duration::from_millis(flush_ms));

        loop {
            tokio::select! {
                maybe_event = rx.recv() => {
                    match maybe_event {
                        Some(ev) => {
                            buffer.push(ev);
                            if buffer.len() >= batch_size {
                                db.flush_batch(&buffer).await;
                                buffer.clear();
                            }
                        }
                        None => {
                            if !buffer.is_empty() {
                                db.flush_batch(&buffer).await;
                            }
                            break;
                        }
                    }
                }
                _ = ticker.tick() => {
                    if !buffer.is_empty() {
                        db.flush_batch(&buffer).await;
                        buffer.clear();
                    }
                }
            }
        }
    });

    let mut recv_buf = vec![0u8; 65535];
    let mut srv_flush_ticker = interval(Duration::from_secs(10));
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Shutdown signal received, flushing queued events...");
                break;
            }
            _ = srv_flush_ticker.tick() => {
                for srv in servers.values_mut() {
                    if let Err(e) = srv.flush_db(&cmd_pool).await {
                        warn!("Periodic flush failed for {}: {}", srv.key(), e);
                    }
                }
            }
            res = socket.recv_from(&mut recv_buf) => {
                let (len, src) = match res {
                    Ok(v) => v,
                    Err(e) => {
                        warn!("UDP recv error: {}", e);
                        continue;
                    }
                };

                let Some(body) = strip_udp_header(&recv_buf[..len]) else {
                    continue;
                };

                let event = parse_log_line(body);

                let srv_key = if servers.contains_key(&src) {
                    Some(src)
                } else {
                    servers
                        .keys()
                        .find(|k| k.ip() == src.ip())
                        .copied()
                        .or_else(|| if servers.len() == 1 { servers.keys().next().copied() } else { None })
                };

                if let parser::LogEvent::Chat { ref player, ref message, .. } = event {
                    let trimmed = message.trim();
                    if trimmed.starts_with('!') || trimmed.starts_with('/') {
                        if let Some(k) = srv_key {
                            if let Some(srv) = servers.get(&k) {
                                let pool = cmd_pool.clone();
                                let game = srv.game.clone();
                                let ip = srv.address.clone();
                                let game_port = srv.port;
                                let plugin_port = srv.plugin_port;
                                let rcon_pass = srv.rcon_pass.clone();
                                let uid = utils::normalize_uniqueid(player.unique_id);
                                let userid = player.user_id;
                                let msg = trimmed.to_string();
                                info!("Command from {} ({} -> {}): {}", player.name, player.unique_id, uid, msg);
                                tokio::spawn(async move {
                                    if let Some(reply) = commands::handle_chat_command(&pool, &game, &uid, &msg).await {
                                        info!("Sending reply to {} ({}): {}", userid, ip, reply);
                                        commands::dispatch::send_player_reply(&ip, game_port, plugin_port, &rcon_pass, userid, &reply).await;
                                    }
                                });
                            }
                        } else {
                            warn!("No matching server for UDP packet from {}", src);
                        }
                    }
                } else if let parser::LogEvent::Kill { ref attacker, ref victim, weapon, headshot } = event {
                    if let Some(k) = srv_key {
                        if let Some(srv) = servers.get(&k) {
                            let ip = srv.address.clone();
                            let game_port = srv.port;
                            let plugin_port = srv.plugin_port;
                            let rcon_pass = srv.rcon_pass.clone();
                            let a_id = attacker.user_id;
                            let v_id = victim.user_id;
                            let a_name = attacker.name.to_string();
                            let v_name = victim.name.to_string();
                            let w = weapon.to_string();
                            let hs_tag = if headshot { " [HS]" } else { "" };
                            tokio::spawn(async move {
                                let msg = format!("Killed {} with {}{}", v_name, w, hs_tag);
                                commands::dispatch::send_player_reply(&ip, game_port, plugin_port, &rcon_pass, a_id, &msg).await;
                                let v_msg = format!("Killed by {} with {}{}", a_name, w, hs_tag);
                                commands::dispatch::send_player_reply(&ip, game_port, plugin_port, &rcon_pass, v_id, &v_msg).await;
                            });
                        }
                    }
                }

                let srv = srv_key.and_then(|k| servers.get_mut(&k));

                if let Some(ev) = handle_event(src, srv, event) {
                    if let Err(e) = tx.try_send(ev) {
                        warn!("Event queue full or closed, dropping event: {}", e);
                    }
                }
            }
        }
    }

    drop(tx);
    let _ = writer_handle.await;

    for srv in servers.values_mut() {
        if let Err(e) = srv.flush_db(&cmd_pool).await {
            warn!("Failed to flush server {} on shutdown: {}", srv.key(), e);
        }
    }

    info!("HLstatsX:CE Rust daemon stopped cleanly.");
}
