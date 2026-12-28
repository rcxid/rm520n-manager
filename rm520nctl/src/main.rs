mod commands;
mod config;
mod ipc;
mod parser;
mod serial;
mod state;

use clap::{Parser, Subcommand};
use config::{
    Config, DEFAULT_BAUDRATE, DEFAULT_DEVICE, DEFAULT_LOCK_ROLLBACK_SECS,
    DEFAULT_POLL_INTERVAL_SECS, DEFAULT_SOCKET, DEFAULT_WATCHDOG_TARGET,
};
use ipc::{Request, SharedState};
use log::{LevelFilter, Log, Metadata, Record};
use serial::SerialWorker;
use state::Snapshot;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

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

fn run_daemon(cfg: Config) {
    log::info!(
        "starting rm520nctl daemon (device={}, baudrate={}, socket={}, poll={}s)",
        cfg.device.display(),
        cfg.baudrate,
        cfg.socket.display(),
        cfg.poll_interval.as_secs()
    );

    let worker = SerialWorker::spawn(cfg.device.to_string_lossy().into_owned(), cfg.baudrate);
    let serial = worker.handle();
    let state: SharedState = Arc::new(RwLock::new(Snapshot::default()));

    // Background polling thread keeps cached status snapshot fresh.
    let poll_state = Arc::clone(&state);
    let poll_serial = serial.clone();
    let poll_interval = cfg.poll_interval.max(Duration::from_secs(1));
    thread::Builder::new()
        .name("rm520n-poller".to_string())
        .spawn(move || loop {
            let prev = poll_state.read().unwrap().clone();
            let next = commands::collect_snapshot(&poll_serial, &prev);
            *poll_state.write().unwrap() = next;
            thread::sleep(poll_interval);
        })
        .expect("failed to spawn poller thread");

    if let Err(e) = ipc::serve_forever(&cfg.socket, state, serial) {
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
        } => {
            let cfg = Config {
                device,
                baudrate,
                socket,
                poll_interval: Duration::from_secs(poll_interval),
                lock_rollback_timeout: Duration::from_secs(lock_rollback_timeout),
                watchdog_enabled,
                watchdog_target,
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
            let req = Request {
                id: Some(1),
                method: method.to_string(),
                params: serde_json::Value::Null,
            };
            let timeout = if refresh {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(5)
            };
            match ipc::call_socket(&socket, &req, timeout) {
                Ok(resp) if resp.ok => {
                    let data = resp.data.unwrap_or(serde_json::Value::Null);
                    let text = if json {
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
        Commands::Neighbors { socket } => {
            let req = Request {
                id: Some(1),
                method: "neighbors".to_string(),
                params: serde_json::Value::Null,
            };
            match ipc::call_socket(&socket, &req, Duration::from_secs(10)) {
                Ok(resp) if resp.ok => {
                    let data = resp.data.unwrap_or(serde_json::Value::Null);
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&data).unwrap_or_default()
                    );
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
}
