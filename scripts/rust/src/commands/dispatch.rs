use tokio::net::UdpSocket;
use tracing::warn;

use crate::rcon::{RconClient, RconProtocol};

/*
 * Reply dispatcher for both SourceMod (RCON hlx_sm_psay) and
 * SwiftlyS2 CS2 plugin (UDP packet to game_port + 1).
 */

pub async fn send_player_reply(
    server_ip: &str,
    game_port: u16,
    plugin_port: u16,
    rcon_pass: &str,
    userid: u32,
    message: &str,
) {
    /* Try SwiftlyS2 UDP receiver first (game_port + 1). */
    let udp_target = format!("{}:{}", server_ip, plugin_port);
    let payload = format!("HLX_CMD:psay|{}|{}\n", userid, message.replace('\n', " "));

    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await {
        if let Err(e) = sock.send_to(payload.as_bytes(), &udp_target).await {
            warn!("SwiftlyS2 UDP reply failed ({}): {}", udp_target, e);
        }
    }

    /* Fall back to SourceMod RCON when an RCON password is configured. */
    if !rcon_pass.is_empty() {
        let addr = format!("{}:{}", server_ip, game_port);
        let client = RconClient::new(addr, rcon_pass, RconProtocol::SourceTcp);
        if let Err(e) = client.psay(userid, message).await {
            warn!("SourceMod RCON psay failed: {}", e);
        }
    }
}
