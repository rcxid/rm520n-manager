use log::{debug, warn};
use serialport::SerialPort;
use std::fmt;
use std::io;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SerialError {
    NotConnected(String),
    Io(String),
    Timeout(Duration),
    ModemError(String),
    WorkerStopped,
}

impl fmt::Display for SerialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SerialError::NotConnected(msg) => write!(f, "serial port not connected: {msg}"),
            SerialError::Io(msg) => write!(f, "serial I/O error: {msg}"),
            SerialError::Timeout(d) => write!(f, "AT command timed out after {}ms", d.as_millis()),
            SerialError::ModemError(msg) => write!(f, "modem returned error: {msg}"),
            SerialError::WorkerStopped => write!(f, "serial worker thread stopped"),
        }
    }
}

impl std::error::Error for SerialError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameStatus {
    Incomplete,
    Ok(String),
    Error(String),
}

/// Inspect accumulated raw AT serial output and determine whether a complete
/// response (ending with `OK`, `ERROR`, `+CME ERROR:`, or `+CMS ERROR:`) has arrived.
/// Strips the echoed command line if present.
pub fn parse_at_frame(cmd: &str, raw: &str) -> FrameStatus {
    let trimmed_cmd = cmd.trim();
    let mut lines: Vec<&str> = Vec::new();

    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        // Skip command echo if it appears before any response content.
        if lines.is_empty() && !trimmed_cmd.is_empty() && l.eq_ignore_ascii_case(trimmed_cmd) {
            continue;
        }
        if l == "OK" {
            return FrameStatus::Ok(lines.join("\n"));
        }
        if l == "ERROR" || l.starts_with("+CME ERROR:") || l.starts_with("+CMS ERROR:") {
            return FrameStatus::Error(l.to_string());
        }
        lines.push(l);
    }

    FrameStatus::Incomplete
}

struct SerialRequest {
    cmd: String,
    timeout: Duration,
    reply: mpsc::Sender<Result<String, SerialError>>,
}

#[derive(Clone)]
pub struct SerialHandle {
    tx: mpsc::Sender<SerialRequest>,
}

impl SerialHandle {
    pub fn send_at(&self, cmd: impl Into<String>, timeout: Duration) -> Result<String, SerialError> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(SerialRequest {
                cmd: cmd.into(),
                timeout,
                reply: reply_tx,
            })
            .map_err(|_| SerialError::WorkerStopped)?;

        reply_rx.recv().map_err(|_| SerialError::WorkerStopped)?
    }
}

pub struct SerialWorker {
    handle: SerialHandle,
    join: Option<JoinHandle<()>>,
}

impl SerialWorker {
    pub fn spawn(device: String, baudrate: u32) -> Self {
        let (tx, rx) = mpsc::channel::<SerialRequest>();
        let join = thread::Builder::new()
            .name("rm520n-serial".to_string())
            .spawn(move || worker_loop(device, baudrate, rx))
            .expect("failed to spawn serial worker thread");

        Self {
            handle: SerialHandle { tx },
            join: Some(join),
        }
    }

    pub fn handle(&self) -> SerialHandle {
        self.handle.clone()
    }

    pub fn join(mut self) {
        drop(self.handle);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn open_port(device: &str, baudrate: u32) -> Result<Box<dyn SerialPort>, SerialError> {
    serialport::new(device, baudrate)
        .timeout(Duration::from_millis(100))
        .open()
        .map_err(|e| SerialError::NotConnected(format!("{device}: {e}")))
}

fn execute_at(
    port: &mut dyn SerialPort,
    cmd: &str,
    timeout: Duration,
) -> Result<String, SerialError> {
    // Discard stale buffered bytes before sending a new command.
    let _ = port.clear(serialport::ClearBuffer::Input);

    let wire_cmd = format!("{}\r\n", cmd.trim());
    debug!("AT >> {}", cmd.trim());

    port.write_all(wire_cmd.as_bytes())
        .map_err(|e| SerialError::Io(e.to_string()))?;
    port.flush().map_err(|e| SerialError::Io(e.to_string()))?;

    let deadline = Instant::now() + timeout;
    let mut raw = String::new();
    let mut buf = [0u8; 512];

    loop {
        if Instant::now() >= deadline {
            return Err(SerialError::Timeout(timeout));
        }

        match port.read(&mut buf) {
            Ok(0) => continue,
            Ok(n) => {
                raw.push_str(&String::from_utf8_lossy(&buf[..n]));
                match parse_at_frame(cmd, &raw) {
                    FrameStatus::Incomplete => continue,
                    FrameStatus::Ok(body) => {
                        debug!("AT << OK ({} bytes)", body.len());
                        return Ok(body);
                    }
                    FrameStatus::Error(err) => {
                        debug!("AT << ERR {err}");
                        return Err(SerialError::ModemError(err));
                    }
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::TimedOut => continue,
            Err(e) => return Err(SerialError::Io(e.to_string())),
        }
    }
}

fn worker_loop(device: String, baudrate: u32, rx: mpsc::Receiver<SerialRequest>) {
    let mut port: Option<Box<dyn SerialPort>> = None;

    while let Ok(req) = rx.recv() {
        if port.is_none() {
            match open_port(&device, baudrate) {
                Ok(mut p) => {
                    // Best-effort disable echo (e.g. after modem reboot resets to ATE1).
                    let _ = execute_at(p.as_mut(), "ATE0", Duration::from_millis(500));
                    port = Some(p);
                }
                Err(e) => {
                    warn!("{e}");
                    let _ = req.reply.send(Err(e));
                    continue;
                }
            }
        }

        let res = execute_at(port.as_mut().unwrap().as_mut(), &req.cmd, req.timeout);
        if matches!(res, Err(SerialError::Io(_))) {
            warn!("closing serial port after I/O error; will reopen on next command");
            port = None;
        }
        let _ = req.reply.send(res);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_ok_with_echo() {
        let raw = "AT+QTEMP\r\n+QTEMP:\"mdm-q6-usr\",\"42\"\r\n\r\nOK\r\n";
        assert_eq!(
            parse_at_frame("AT+QTEMP", raw),
            FrameStatus::Ok("+QTEMP:\"mdm-q6-usr\",\"42\"".to_string())
        );
    }

    #[test]
    fn frame_incomplete_without_terminator() {
        let raw = "AT+QTEMP\r\n+QTEMP:\"mdm-q6-usr\",\"42\"\r\n";
        assert_eq!(parse_at_frame("AT+QTEMP", raw), FrameStatus::Incomplete);
    }

    #[test]
    fn frame_error_cme() {
        let raw = "AT+CPIN?\r\n+CME ERROR: 10\r\n";
        assert_eq!(
            parse_at_frame("AT+CPIN?", raw),
            FrameStatus::Error("+CME ERROR: 10".to_string())
        );
    }

    #[test]
    fn frame_plain_error() {
        let raw = "AT+BAD\r\nERROR\r\n";
        assert_eq!(
            parse_at_frame("AT+BAD", raw),
            FrameStatus::Error("ERROR".to_string())
        );
    }

    #[test]
    fn frame_empty_ok() {
        assert_eq!(parse_at_frame("AT", "AT\r\nOK\r\n"), FrameStatus::Ok(String::new()));
    }
}
