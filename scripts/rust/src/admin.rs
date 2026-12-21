use tracing::{info, warn};

use crate::rcon::{RconClient, RconProtocol};
use crate::server::Server;

/*
 * Handles control/admin commands sent from the HLstatsX web panel.
 */

pub async fn execute_admin_command(server: &Server, raw_command: &str) -> Result<String, String> {
    let cmd = raw_command.trim();
    if cmd.is_empty() {
        return Err("Empty admin command".to_string());
    }
    if server.rcon_pass.is_empty() {
        return Err(format!("No RCON password configured for {}", server.key()));
    }

    let addr = format!("{}:{}", server.address, server.port);
    let client = RconClient::new(addr, &server.rcon_pass, RconProtocol::SourceTcp);
    info!("Executing admin command on {}: {}", server.key(), cmd);

    let res = client.exec(cmd).await;
    if let Err(ref e) = res {
        warn!("Admin command failed on {}: {}", server.key(), e);
    }
    res
}
