use crate::rcon::{RconClient, RconProtocol};
use crate::server::Server;
use tracing::debug;

/*
 * Team balancer and periodic server broadcast helpers.
 */

pub fn should_warn_imbalance(server: &Server) -> bool {
    if !server.ba_enabled {
        return false;
    }
    (server.ba_ct_wins - server.ba_ts_wins).abs() >= 3
}

pub async fn broadcast_message(server: &Server, message: &str) {
    if server.rcon_pass.is_empty() || message.is_empty() {
        return;
    }
    let addr = format!("{}:{}", server.address, server.port);
    let client = RconClient::new(addr, &server.rcon_pass, RconProtocol::SourceTcp);
    if let Err(e) = client.say(message).await {
        debug!("Broadcast failed on {}: {}", server.key(), e);
    }
}
