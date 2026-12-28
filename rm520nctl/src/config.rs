use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_DEVICE: &str = "/dev/ttyUSB2";
pub const DEFAULT_BAUDRATE: u32 = 115_200;
pub const DEFAULT_SOCKET: &str = "/run/rm520nctl.sock";
pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 5;
pub const DEFAULT_LOCK_ROLLBACK_SECS: u64 = 120;
pub const DEFAULT_WATCHDOG_TARGET: &str = "223.5.5.5";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub device: PathBuf,
    pub baudrate: u32,
    pub socket: PathBuf,
    pub poll_interval: Duration,
    pub lock_rollback_timeout: Duration,
    pub watchdog_enabled: bool,
    pub watchdog_target: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            device: PathBuf::from(DEFAULT_DEVICE),
            baudrate: DEFAULT_BAUDRATE,
            socket: PathBuf::from(DEFAULT_SOCKET),
            poll_interval: Duration::from_secs(DEFAULT_POLL_INTERVAL_SECS),
            lock_rollback_timeout: Duration::from_secs(DEFAULT_LOCK_ROLLBACK_SECS),
            watchdog_enabled: false,
            watchdog_target: DEFAULT_WATCHDOG_TARGET.to_string(),
        }
    }
}
