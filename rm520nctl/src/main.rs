mod config;
mod parser;
mod serial;
mod state;

use clap::{Parser, Subcommand};
use config::{
    Config, DEFAULT_BAUDRATE, DEFAULT_DEVICE, DEFAULT_LOCK_ROLLBACK_SECS,
    DEFAULT_POLL_INTERVAL_SECS, DEFAULT_SOCKET, DEFAULT_WATCHDOG_TARGET,
};
use log::{Level, LevelFilter, Log, Metadata, Record};
use serial::SerialWorker;
use std::path::PathBuf;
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
    /// Send a raw AT command directly to the serial device
    At {
        /// AT command to send (e.g. "ATI" or "AT+QTEMP")
        cmd: String,
        #[arg(long, default_value = DEFAULT_DEVICE)]
        device: PathBuf,
        #[arg(long, default_value_t = DEFAULT_BAUDRATE)]
        baudrate: u32,
        #[arg(long, default_value_t = 2000)]
        timeout_ms: u64,
    },
    /// Query cached modem status (IPC wired up in M2)
    Status,
}

fn init_logger(verbose: bool) {
    let level = if verbose {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(level);
    let _ = Level::Info;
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
            log::info!("rm520nctl daemon config loaded: {cfg:?}");
            eprintln!("daemon IPC loop will be implemented in M2");
        }
        Commands::At {
            cmd,
            device,
            baudrate,
            timeout_ms,
        } => {
            let worker = SerialWorker::spawn(device.to_string_lossy().into_owned(), baudrate);
            let res = worker
                .handle()
                .send_at(cmd, Duration::from_millis(timeout_ms));
            worker.join();
            match res {
                Ok(body) => {
                    println!("{body}");
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Status => {
            eprintln!("status IPC client will be implemented in M2");
        }
    }
}
