use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::timeout;

/*
 * Unified async RCON client combining:
 * - Source / CS2 TCP RCON (ported from scripts/TRcon.pm)
 * - Legacy HLDS / GoldSrc UDP RCON (ported from scripts/BASTARDrcon.pm)
 */

const SERVERDATA_EXECCOMMAND: i32 = 2;
const SERVERDATA_AUTH: i32 = 3;
const RCON_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RconProtocol {
    SourceTcp,
    HldsUdp,
}

#[derive(Debug, Clone)]
pub struct RconClient {
    pub addr: String,
    pub password: String,
    pub protocol: RconProtocol,
}

impl RconClient {
    pub fn new(addr: impl Into<String>, password: impl Into<String>, protocol: RconProtocol) -> Self {
        Self {
            addr: addr.into(),
            password: password.into(),
            protocol,
        }
    }

    pub async fn exec(&self, command: &str) -> Result<String, String> {
        match self.protocol {
            RconProtocol::SourceTcp => send_rcon(&self.addr, &self.password, command).await,
            RconProtocol::HldsUdp => send_hlds_rcon(&self.addr, &self.password, command).await,
        }
    }

    pub async fn psay(&self, userid: u32, message: &str) -> Result<String, String> {
        let escaped = message.replace('"', "'");
        self.exec(&format!("hlx_sm_psay \"{}\" \"{}\"", userid, escaped))
            .await
    }

    pub async fn say(&self, message: &str) -> Result<String, String> {
        let escaped = message.replace('"', "'");
        self.exec(&format!("say \"{}\"", escaped)).await
    }

    pub async fn kick(&self, userid: u32, reason: &str) -> Result<String, String> {
        let escaped = reason.replace('"', "'");
        self.exec(&format!("kickid {} \"{}\"", userid, escaped)).await
    }
}

pub async fn send_rcon(addr: &str, password: &str, command: &str) -> Result<String, String> {
    let mut stream = timeout(RCON_TIMEOUT, TcpStream::connect(addr))
        .await
        .map_err(|_| format!("RCON connect timeout ({})", addr))?
        .map_err(|e| format!("RCON connect failed ({}): {}", addr, e))?;

    write_packet(&mut stream, 1, SERVERDATA_AUTH, password).await?;
    let (auth_id, _) = read_packet(&mut stream).await?;
    if auth_id == -1 {
        return Err("RCON authentication rejected".to_string());
    }

    write_packet(&mut stream, 2, SERVERDATA_EXECCOMMAND, command).await?;
    let (_, body) = read_packet(&mut stream).await?;
    Ok(body)
}

/*
 * Legacy GoldSrc/HL1 UDP RCON challenge + command flow (BASTARDrcon.pm).
 */
pub async fn send_hlds_rcon(addr: &str, password: &str, command: &str) -> Result<String, String> {
    let remote: SocketAddr = addr
        .parse()
        .map_err(|e| format!("Invalid HLDS RCON addr ({}): {}", addr, e))?;
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("UDP bind failed: {}", e))?;

    let challenge_pkt = b"\xFF\xFF\xFF\xFFchallenge rcon\n";
    socket
        .send_to(challenge_pkt, remote)
        .await
        .map_err(|e| format!("HLDS challenge send failed: {}", e))?;

    let mut buf = [0u8; 4096];
    let (n, _) = timeout(RCON_TIMEOUT, socket.recv_from(&mut buf))
        .await
        .map_err(|_| "HLDS challenge timeout".to_string())?
        .map_err(|e| format!("HLDS challenge recv failed: {}", e))?;

    let challenge_resp = String::from_utf8_lossy(&buf[..n]);
    let challenge = challenge_resp
        .split_whitespace()
        .last()
        .ok_or_else(|| "Missing HLDS challenge token".to_string())?;

    let mut cmd_pkt = Vec::with_capacity(64 + password.len() + command.len());
    cmd_pkt.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    cmd_pkt.extend_from_slice(
        format!("rcon {} \"{}\" {}\n", challenge, password, command).as_bytes(),
    );

    socket
        .send_to(&cmd_pkt, remote)
        .await
        .map_err(|e| format!("HLDS RCON command send failed: {}", e))?;

    let (m, _) = timeout(RCON_TIMEOUT, socket.recv_from(&mut buf))
        .await
        .map_err(|_| "HLDS RCON response timeout".to_string())?
        .map_err(|e| format!("HLDS RCON response recv failed: {}", e))?;

    let start = if m >= 5 && buf[..4] == [0xFF, 0xFF, 0xFF, 0xFF] {
        5
    } else {
        0
    };
    Ok(String::from_utf8_lossy(&buf[start..m]).to_string())
}

async fn write_packet(
    stream: &mut TcpStream,
    id: i32,
    kind: i32,
    body: &str,
) -> Result<(), String> {
    let body_bytes = body.as_bytes();
    let size = (4 + 4 + body_bytes.len() + 2) as i32;

    let mut buf = Vec::with_capacity(4 + size as usize);
    buf.extend_from_slice(&size.to_le_bytes());
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&kind.to_le_bytes());
    buf.extend_from_slice(body_bytes);
    buf.extend_from_slice(&[0u8, 0u8]);

    timeout(RCON_TIMEOUT, stream.write_all(&buf))
        .await
        .map_err(|_| "RCON write timeout".to_string())?
        .map_err(|e| format!("RCON write failed: {}", e))
}

async fn read_packet(stream: &mut TcpStream) -> Result<(i32, String), String> {
    let mut size_buf = [0u8; 4];
    timeout(RCON_TIMEOUT, stream.read_exact(&mut size_buf))
        .await
        .map_err(|_| "RCON read size timeout".to_string())?
        .map_err(|e| format!("RCON read size failed: {}", e))?;

    let size = i32::from_le_bytes(size_buf);
    if !(10..=65536).contains(&size) {
        return Err(format!("Invalid RCON packet size: {}", size));
    }

    let mut payload = vec![0u8; size as usize];
    timeout(RCON_TIMEOUT, stream.read_exact(&mut payload))
        .await
        .map_err(|_| "RCON read body timeout".to_string())?
        .map_err(|e| format!("RCON read body failed: {}", e))?;

    let id = i32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let body_end = payload.len().saturating_sub(2);
    let body = String::from_utf8_lossy(&payload[8..body_end]).to_string();
    Ok((id, body))
}
