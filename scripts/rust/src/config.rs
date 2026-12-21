use std::fs;
use std::path::Path;

/*
 * Parsed representation of hlstats.conf compatible with the original Perl daemon.
 */
#[derive(Debug, Clone)]
pub struct Config {
    pub db_host: String,
    pub db_port: u16,
    pub db_username: String,
    pub db_password: String,
    pub db_name: String,
    pub bind_ip: String,
    pub port: u16,
    pub event_queue_size: usize,
    pub debug_level: u8,
    pub db_pool_size: u32,
    pub flush_interval_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            db_host: "127.0.0.1".to_string(),
            db_port: 3306,
            db_username: String::new(),
            db_password: String::new(),
            db_name: String::new(),
            bind_ip: "0.0.0.0".to_string(),
            port: 27500,
            event_queue_size: 10,
            debug_level: 1,
            db_pool_size: 8,
            flush_interval_ms: 500,
        }
    }
}

impl Config {
    /*
     * Load settings from an hlstats.conf file, ignoring blank lines and '#' comments.
     */
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let content = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed to read config {:?}: {}", path.as_ref(), e))?;
        let mut cfg = Self::default();

        for (line_no, raw) in content.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let mut parts = line.splitn(2, char::is_whitespace);
            let key = parts.next().unwrap_or("").trim();
            let val = parts
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');

            match key {
                "DBHost" => {
                    if let Some((host, port_str)) = val.split_once(':') {
                        cfg.db_host = host.trim().to_string();
                        cfg.db_port = port_str.trim().parse().map_err(|_| {
                            format!("Invalid DBHost port at line {}", line_no + 1)
                        })?;
                    } else if !val.is_empty() {
                        cfg.db_host = val.to_string();
                    }
                }
                "DBUsername" => cfg.db_username = val.to_string(),
                "DBPassword" => cfg.db_password = val.to_string(),
                "DBName" => cfg.db_name = val.to_string(),
                "BindIP" => {
                    cfg.bind_ip = if val.is_empty() {
                        "0.0.0.0".to_string()
                    } else {
                        val.to_string()
                    };
                }
                "Port" => {
                    cfg.port = val
                        .parse()
                        .map_err(|_| format!("Invalid Port at line {}", line_no + 1))?;
                }
                "EventQueueSize" => {
                    cfg.event_queue_size = val
                        .parse()
                        .map_err(|_| format!("Invalid EventQueueSize at line {}", line_no + 1))?;
                }
                "DebugLevel" => {
                    cfg.debug_level = val
                        .parse()
                        .map_err(|_| format!("Invalid DebugLevel at line {}", line_no + 1))?;
                }
                "DBPoolSize" => {
                    cfg.db_pool_size = val
                        .parse()
                        .map_err(|_| format!("Invalid DBPoolSize at line {}", line_no + 1))?;
                }
                "FlushIntervalMs" => {
                    cfg.flush_interval_ms = val
                        .parse()
                        .map_err(|_| format!("Invalid FlushIntervalMs at line {}", line_no + 1))?;
                }
                _ => {
                    /* Ignore Perl-specific keys such as CpanelHack for drop-in compatibility. */
                }
            }
        }

        if cfg.db_name.is_empty() {
            return Err("DBName is empty in config".to_string());
        }

        Ok(cfg)
    }

    pub fn mysql_url(&self) -> String {
        format!(
            "mysql://{}:{}@{}:{}/{}",
            self.db_username, self.db_password, self.db_host, self.db_port, self.db_name
        )
    }

    #[allow(dead_code)]
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.bind_ip, self.port)
    }
}
