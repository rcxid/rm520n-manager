mod commands;
mod config;
mod ipc;
mod parser;
mod serial;
mod sms;
mod state;
mod watchdog;

use clap::{Parser, Subcommand};
use config::{
    Config, DEFAULT_BAUDRATE, DEFAULT_DEVICE, DEFAULT_LOCK_ROLLBACK_SECS,
    DEFAULT_POLL_INTERVAL_SECS, DEFAULT_SOCKET, DEFAULT_WATCHDOG_COOLDOWN_SECS,
    DEFAULT_WATCHDOG_FAIL_THRESHOLD, DEFAULT_WATCHDOG_INTERFACES, DEFAULT_WATCHDOG_INTERVAL_SECS,
    DEFAULT_WATCHDOG_MAX_REBOOTS, DEFAULT_WATCHDOG_TARGET,
};
use ipc::{Request, SharedState};
use log::{LevelFilter, Log, Metadata, Record};
use serial::SerialWorker;
use state::{SimStatus, Snapshot};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use watchdog::{LockGuard, NetworkWatchdog, WatchdogAction};

struct StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!("[{}] {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

#[derive(Parser)]
#[command(name = "rm520nctl", version, about = "Quectel RM520N-GL 5G modem manager")]
struct Cli {
    /// Increase logging verbosity (-v debug)
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the rm520nctl background daemon
    Daemon {
        #[arg(long, default_value = DEFAULT_DEVICE)]
        device: PathBuf,
        #[arg(long, default_value_t = DEFAULT_BAUDRATE)]
        baudrate: u32,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
        #[arg(long, default_value_t = DEFAULT_POLL_INTERVAL_SECS)]
        poll_interval: u64,
        #[arg(long, default_value_t = DEFAULT_LOCK_ROLLBACK_SECS)]
        lock_rollback_timeout: u64,
        #[arg(long)]
        watchdog_enabled: bool,
        #[arg(long, default_value = DEFAULT_WATCHDOG_TARGET)]
        watchdog_target: String,
        #[arg(long, default_value = DEFAULT_WATCHDOG_INTERFACES)]
        watchdog_interfaces: String,
        #[arg(long, default_value_t = DEFAULT_WATCHDOG_INTERVAL_SECS)]
        watchdog_interval: u64,
        #[arg(long, default_value_t = DEFAULT_WATCHDOG_FAIL_THRESHOLD)]
        watchdog_fail_threshold: u32,
        #[arg(long, default_value_t = DEFAULT_WATCHDOG_COOLDOWN_SECS)]
        watchdog_cooldown: u64,
        #[arg(long, default_value_t = DEFAULT_WATCHDOG_MAX_REBOOTS)]
        watchdog_max_reboots: u32,
    },
    /// Send an AT command (via daemon socket by default, or --direct to serial device)
    At {
        /// AT command to send (e.g. "ATI" or "AT+QTEMP")
        cmd: String,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
        #[arg(long)]
        direct: bool,
        #[arg(long, default_value = DEFAULT_DEVICE)]
        device: PathBuf,
        #[arg(long, default_value_t = DEFAULT_BAUDRATE)]
        baudrate: u32,
        #[arg(long, default_value_t = 2000)]
        timeout_ms: u64,
    },
    /// Query cached modem status from the daemon
    Status {
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
        /// Force an immediate AT poll instead of reading cached state
        #[arg(long)]
        refresh: bool,
        /// Output compact JSON
        #[arg(long)]
        json: bool,
    },
    /// Scan nearby 4G/5G neighbor cells via the daemon
    Neighbors {
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Query current network mode and band lock configuration
    Bands {
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Set network mode preference (AUTO, LTE, NR5G, LTE:NR5G)
    SetMode {
        mode: String,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Set NR5G SA/NSA mode (0=auto, 1=NSA only, 2=SA only)
    SetNr5gMode {
        mode: u8,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Restore default RM520N-GL bands (lte_band, nr5g_band, or nsa_nr5g_band)
    ResetBands {
        key: String,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Lock a 4G or 5G cell (starts auto-rollback guard until confirm-lock)
    LockCell {
        #[arg(long)]
        rat: String,
        #[arg(long)]
        pci: u32,
        #[arg(long)]
        arfcn: u32,
        #[arg(long)]
        scs: Option<u32>,
        #[arg(long)]
        band: Option<u32>,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Confirm an active cell lock and cancel auto-rollback
    ConfirmLock {
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Unlock cells (4g, 5g, or all)
    UnlockCell {
        #[arg(long, default_value = "all")]
        rat: String,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Soft-reboot the RM520N-GL modem (AT+CFUN=1,1)
    Reboot {
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Enable or disable QMAP MPDN rule 0 (PDP 1 auto-connect for eth1)
    SetQmap {
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        enabled: bool,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Manage SMS messages (list, send, delete)
    Sms {
        #[command(subcommand)]
        action: SmsAction,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
    /// Execute a raw IPC method and return the full JSON envelope (used by rpcd fallback)
    Rpc {
        method: String,
        #[arg(long, default_value = "{}")]
        params: String,
        #[arg(long, default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
    },
}

#[derive(Subcommand)]
enum SmsAction {
    /// List stored SMS messages (PDU decoded with multipart merge)
    List,
    /// Send an SMS message (auto-selects GSM-7 or UCS-2 for Chinese)
    Send { to: String, text: String },
    /// Delete a stored SMS message by index
    Delete { index: u32 },
}

fn init_logger(verbose: bool) {
    let level = if verbose {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(level);
}

fn call_and_print(
    socket: &Path,
    method: &str,
    params: serde_json::Value,
    timeout: Duration,
    compact: bool,
) {
    let req = Request {
        id: Some(1),
        method: method.to_string(),
        params,
    };
    match ipc::call_socket(socket, &req, timeout) {
        Ok(resp) if resp.ok => {
            let data = resp.data.unwrap_or(serde_json::Value::Null);
            let text = if compact {
                serde_json::to_string(&data)
            } else {
                serde_json::to_string_pretty(&data)
            };
            match text {
                Ok(s) => println!("{s}"),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Ok(resp) => {
            let msg = resp
                .error
                .map(|e| format!("{}: {}", e.code, e.message))
                .unwrap_or_else(|| "unknown error".to_string());
            eprintln!("error: {msg}");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

fn run_daemon(cfg: Config) {
    log::info!(
        "starting rm520nctl daemon (device={}, baudrate={}, socket={}, poll={}s, rollback={}s)",
        cfg.device.display(),
        cfg.baudrate,
        cfg.socket.display(),
        cfg.poll_interval.as_secs(),
        cfg.lock_rollback_timeout.as_secs()
    );

    let worker = SerialWorker::spawn(cfg.device.to_string_lossy().into_owned(), cfg.baudrate);
    let serial = worker.handle();
    let state: SharedState = Arc::new(RwLock::new(Snapshot::default()));
    let guard = Arc::new(LockGuard::new());
    let watchdog = Arc::new(NetworkWatchdog::new(
        cfg.watchdog_enabled,
        cfg.watchdog_fail_threshold,
        cfg.watchdog_cooldown,
        cfg.watchdog_max_reboots,
    ));

    // Background polling thread keeps cached status snapshot fresh and enforces lock rollback.
    let poll_state = Arc::clone(&state);
    let poll_serial = serial.clone();
    let poll_guard = Arc::clone(&guard);
    let poll_watchdog = Arc::clone(&watchdog);
    let poll_interval = cfg.poll_interval.max(Duration::from_secs(1));
    thread::Builder::new()
        .name("rm520n-poller".to_string())
        .spawn(move || loop {
            if let Some(rat) = poll_guard.take_if_expired() {
                log::warn!("cell-lock guard expired for {rat}; auto-unlocking all cells");
                if let Err(e) = commands::unlock_cell(&poll_serial, "all") {
                    log::error!("auto-unlock failed: {e}");
                }
            }

            let prev = poll_state.read().unwrap().clone();
            let mut next = commands::collect_snapshot(&poll_serial, &prev);
            next.lock_guard = poll_guard.snapshot();
            next.watchdog = poll_watchdog.snapshot();
            *poll_state.write().unwrap() = next;
            thread::sleep(poll_interval);
        })
        .expect("failed to spawn poller thread");

    // Optional two-tier connectivity watchdog thread.
    if cfg.watchdog_enabled {
        let wd = Arc::clone(&watchdog);
        let wd_state = Arc::clone(&state);
        let wd_serial = serial.clone();
        let wd_target = cfg.watchdog_target.clone();
        let wd_ifaces = cfg.watchdog_interfaces.clone();
        let wd_interval = cfg.watchdog_interval.max(Duration::from_secs(5));
        thread::Builder::new()
            .name("rm520n-watchdog".to_string())
            .spawn(move || {
                // Allow modem and network stack to settle after boot.
                thread::sleep(Duration::from_secs(30));
                loop {
                    if commands::probe_ping(&wd_target) {
                        wd.record_success();
                    } else {
                        let sim_ready = wd_state.read().unwrap().sim == Some(SimStatus::Ready);
                        match wd.record_failure(sim_ready) {
                            WatchdogAction::RestartInterfaces => {
                                log::warn!("watchdog restarting interfaces: {:?}", wd_ifaces);
                                commands::restart_interfaces(&wd_ifaces);
                            }
                            WatchdogAction::RebootModem => {
                                log::warn!("watchdog rebooting modem (AT+CFUN=1,1)");
                                if let Err(e) = commands::reboot_modem(&wd_serial) {
                                    log::error!("watchdog modem reboot failed: {e}");
                                }
                            }
                            WatchdogAction::Exhausted => {
                                log::warn!("watchdog reached max reboots; waiting for recovery");
                            }
                            WatchdogAction::None => {}
                        }
                    }
                    thread::sleep(wd_interval);
                }
            })
            .expect("failed to spawn watchdog thread");
    }

    if let Err(e) = ipc::serve_forever(
        &cfg.socket,
        state,
        serial,
        guard,
        watchdog,
        cfg.lock_rollback_timeout,
    ) {
        log::error!("IPC server failed: {e}");
        std::process::exit(1);
    }
    worker.join();
}

fn main() {
    let cli = Cli::parse();
    init_logger(cli.verbose);

    match cli.command {
        Commands::Daemon {
            device,
            baudrate,
            socket,
            poll_interval,
            lock_rollback_timeout,
            watchdog_enabled,
            watchdog_target,
            watchdog_interfaces,
            watchdog_interval,
            watchdog_fail_threshold,
            watchdog_cooldown,
            watchdog_max_reboots,
        } => {
            let cfg = Config {
                device,
                baudrate,
                socket,
                poll_interval: Duration::from_secs(poll_interval),
                lock_rollback_timeout: Duration::from_secs(lock_rollback_timeout),
                watchdog_enabled,
                watchdog_target,
                watchdog_interfaces: watchdog_interfaces
                    .split_whitespace()
                    .map(str::to_string)
                    .collect(),
                watchdog_interval: Duration::from_secs(watchdog_interval),
                watchdog_fail_threshold,
                watchdog_cooldown: Duration::from_secs(watchdog_cooldown),
                watchdog_max_reboots,
            };
            run_daemon(cfg);
        }
        Commands::At {
            cmd,
            socket,
            direct,
            device,
            baudrate,
            timeout_ms,
        } => {
            if direct {
                let worker = SerialWorker::spawn(device.to_string_lossy().into_owned(), baudrate);
                let res = worker
                    .handle()
                    .send_at(cmd, Duration::from_millis(timeout_ms));
                worker.join();
                match res {
                    Ok(body) => println!("{body}"),
                    Err(e) => {
                        eprintln!("error: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                let req = Request {
                    id: Some(1),
                    method: "at".to_string(),
                    params: serde_json::json!({ "cmd": cmd, "timeout_ms": timeout_ms }),
                };
                match ipc::call_socket(&socket, &req, Duration::from_millis(timeout_ms + 2000)) {
                    Ok(resp) if resp.ok => {
                        if let Some(body) = resp
                            .data
                            .as_ref()
                            .and_then(|d| d.get("response"))
                            .and_then(|v| v.as_str())
                        {
                            println!("{body}");
                        }
                    }
                    Ok(resp) => {
                        let msg = resp
                            .error
                            .map(|e| format!("{}: {}", e.code, e.message))
                            .unwrap_or_else(|| "unknown error".to_string());
                        eprintln!("error: {msg}");
                        std::process::exit(1);
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        std::process::exit(1);
                    }
                }
            }
        }
        Commands::Status {
            socket,
            refresh,
            json,
        } => {
            let method = if refresh { "refresh" } else { "status" };
            let timeout = if refresh {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(5)
            };
            call_and_print(&socket, method, serde_json::Value::Null, timeout, json);
        }
        Commands::Neighbors { socket } => {
            call_and_print(
                &socket,
                "neighbors",
                serde_json::Value::Null,
                Duration::from_secs(10),
                false,
            );
        }
        Commands::Bands { socket } => {
            call_and_print(
                &socket,
                "get_band_config",
                serde_json::Value::Null,
                Duration::from_secs(10),
                false,
            );
        }
        Commands::SetMode { mode, socket } => {
            call_and_print(
                &socket,
                "set_mode",
                serde_json::json!({ "mode": mode }),
                Duration::from_secs(10),
                false,
            );
        }
        Commands::SetNr5gMode { mode, socket } => {
            call_and_print(
                &socket,
                "set_nr5g_mode",
                serde_json::json!({ "mode": mode }),
                Duration::from_secs(10),
                false,
            );
        }
        Commands::ResetBands { key, socket } => {
            call_and_print(
                &socket,
                "reset_bands",
                serde_json::json!({ "key": key }),
                Duration::from_secs(10),
                false,
            );
        }
        Commands::LockCell {
            rat,
            pci,
            arfcn,
            scs,
            band,
            socket,
        } => {
            let params = if rat.eq_ignore_ascii_case("4g") {
                serde_json::json!({ "rat": "4g", "earfcn": arfcn, "pci": pci })
            } else {
                serde_json::json!({ "rat": "5g", "pci": pci, "arfcn": arfcn, "scs": scs, "band": band })
            };
            call_and_print(&socket, "lock_cell", params, Duration::from_secs(10), false);
        }
        Commands::ConfirmLock { socket } => {
            call_and_print(
                &socket,
                "confirm_lock",
                serde_json::Value::Null,
                Duration::from_secs(5),
                false,
            );
        }
        Commands::UnlockCell { rat, socket } => {
            call_and_print(
                &socket,
                "unlock_cell",
                serde_json::json!({ "rat": rat }),
                Duration::from_secs(10),
                false,
            );
        }
        Commands::Reboot { socket } => {
            call_and_print(
                &socket,
                "reboot_modem",
                serde_json::Value::Null,
                Duration::from_secs(10),
                false,
            );
        }
        Commands::SetQmap { enabled, socket } => {
            call_and_print(
                &socket,
                "set_qmap",
                serde_json::json!({ "enabled": enabled }),
                Duration::from_secs(10),
                false,
            );
        }
        Commands::Sms { action, socket } => match action {
            SmsAction::List => call_and_print(
                &socket,
                "sms_list",
                serde_json::Value::Null,
                Duration::from_secs(15),
                false,
            ),
            SmsAction::Send { to, text } => call_and_print(
                &socket,
                "sms_send",
                serde_json::json!({ "to": to, "text": text }),
                Duration::from_secs(15),
                false,
            ),
            SmsAction::Delete { index } => call_and_print(
                &socket,
                "sms_delete",
                serde_json::json!({ "index": index }),
                Duration::from_secs(10),
                false,
            ),
        },
        Commands::Rpc {
            method,
            params,
            socket,
        } => {
            let parsed_params = match serde_json::from_str::<serde_json::Value>(&params) {
                Ok(v) => v,
                Err(e) => {
                    println!(
                        "{}",
                        serde_json::to_string(&ipc::Response::err(
                            Some(1),
                            "INVALID_JSON",
                            e.to_string()
                        ))
                        .unwrap_or_default()
                    );
                    return;
                }
            };
            let req = Request {
                id: Some(1),
                method,
                params: parsed_params,
            };
            let resp = match ipc::call_socket(&socket, &req, Duration::from_secs(15)) {
                Ok(r) => r,
                Err(e) => ipc::Response::err(Some(1), "IPC_ERROR", e),
            };
            println!("{}", serde_json::to_string(&resp).unwrap_or_default());
        }
    }
}
