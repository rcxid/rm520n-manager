use crate::commands;
use crate::serial::{SerialError, SerialHandle};
use crate::sms;
use crate::state::{SimStatus, Snapshot};
use crate::watchdog::{LockGuard, NetworkWatchdog};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

pub type SharedState = Arc<RwLock<Snapshot>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub id: Option<u64>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

impl Response {
    pub fn ok(id: Option<u64>, data: Value) -> Self {
        Self {
            id,
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn err(id: Option<u64>, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            data: None,
            error: Some(ErrorBody {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

fn error_code(err: &SerialError) -> &'static str {
    match err {
        SerialError::NotConnected(_) => "NOT_CONNECTED",
        SerialError::Io(_) => "IO_ERROR",
        SerialError::Timeout(_) => "TIMEOUT",
        SerialError::ModemError(_) => "MODEM_ERROR",
        SerialError::WorkerStopped => "WORKER_STOPPED",
    }
}

pub fn handle_request(
    req: Request,
    state: &SharedState,
    serial: &SerialHandle,
    guard: &Arc<LockGuard>,
    watchdog: &Arc<NetworkWatchdog>,
    lock_rollback_timeout: Duration,
) -> Response {
    match req.method.as_str() {
        "status" => {
            let mut snap = state.read().unwrap().clone();
            snap.lock_guard = guard.snapshot();
            snap.watchdog = watchdog.snapshot();
            match serde_json::to_value(snap) {
                Ok(v) => Response::ok(req.id, v),
                Err(e) => Response::err(req.id, "SERIALIZE_ERROR", e.to_string()),
            }
        }
        "refresh" => {
            let prev = state.read().unwrap().clone();
            let mut next = commands::collect_snapshot(serial, &prev);
            next.lock_guard = guard.snapshot();
            next.watchdog = watchdog.snapshot();
            *state.write().unwrap() = next.clone();
            match serde_json::to_value(next) {
                Ok(v) => Response::ok(req.id, v),
                Err(e) => Response::err(req.id, "SERIALIZE_ERROR", e.to_string()),
            }
        }
        "neighbors" => match commands::query_neighbors(serial) {
            Ok(cells) => match serde_json::to_value(cells) {
                Ok(v) => Response::ok(req.id, v),
                Err(e) => Response::err(req.id, "SERIALIZE_ERROR", e.to_string()),
            },
            Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
        },
        "get_band_config" => match commands::get_band_config(serial) {
            Ok(cfg) => match serde_json::to_value(cfg) {
                Ok(v) => Response::ok(req.id, v),
                Err(e) => Response::err(req.id, "SERIALIZE_ERROR", e.to_string()),
            },
            Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
        },
        "set_mode" => {
            let raw = req.params.get("mode").and_then(Value::as_str).unwrap_or("");
            let mode = match commands::validate_mode(raw) {
                Ok(m) => m,
                Err(e) => return Response::err(req.id, "INVALID_PARAMS", e),
            };
            match commands::set_mode(serial, &mode) {
                Ok(m) => Response::ok(req.id, serde_json::json!({ "mode_pref": m })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "set_nr5g_mode" => {
            let Some(mode) = req.params.get("mode").and_then(Value::as_u64) else {
                return Response::err(req.id, "INVALID_PARAMS", "missing params.mode (0, 1, or 2)");
            };
            if mode > 2 {
                return Response::err(
                    req.id,
                    "INVALID_PARAMS",
                    "params.mode must be 0 (auto), 1 (NSA only), or 2 (SA only)",
                );
            }
            match commands::set_nr5g_mode(serial, mode as u8) {
                Ok(m) => Response::ok(req.id, serde_json::json!({ "nr5g_disable_mode": m })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "reset_bands" => {
            let key = req
                .params
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("");
            let list = match commands::default_bands(key) {
                Ok(l) => l,
                Err(e) => return Response::err(req.id, "INVALID_PARAMS", e),
            };
            match commands::set_bands(serial, key, list) {
                Ok(()) => Response::ok(req.id, serde_json::json!({ "key": key, "bands": list })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "set_bands" => {
            let key = req
                .params
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !matches!(key, "lte_band" | "nr5g_band" | "nsa_nr5g_band") {
                return Response::err(
                    req.id,
                    "INVALID_PARAMS",
                    "params.key must be lte_band, nr5g_band, or nsa_nr5g_band",
                );
            }
            let bands: Vec<u32> = req
                .params
                .get("bands")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().map(|n| n as u32))
                        .collect()
                })
                .unwrap_or_default();
            let list = match commands::format_band_list(&bands) {
                Ok(l) => l,
                Err(e) => return Response::err(req.id, "INVALID_PARAMS", e),
            };
            match commands::set_bands(serial, key, &list) {
                Ok(()) => Response::ok(req.id, serde_json::json!({ "key": key, "bands": list })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "lock_cell" => {
            let rat = req
                .params
                .get("rat")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let res = match rat.as_str() {
                "4g" => {
                    let Some(earfcn) = req.params.get("earfcn").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.earfcn");
                    };
                    let Some(pci) = req.params.get("pci").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.pci");
                    };
                    commands::lock_cell_4g(serial, earfcn as u32, pci as u32)
                }
                "5g" => {
                    let Some(pci) = req.params.get("pci").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.pci");
                    };
                    let Some(arfcn) = req.params.get("arfcn").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.arfcn");
                    };
                    let Some(scs) = req.params.get("scs").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.scs");
                    };
                    let Some(band) = req.params.get("band").and_then(Value::as_u64) else {
                        return Response::err(req.id, "INVALID_PARAMS", "missing params.band");
                    };
                    commands::lock_cell_5g(
                        serial,
                        pci as u32,
                        arfcn as u32,
                        scs as u32,
                        band as u32,
                    )
                }
                _ => {
                    return Response::err(req.id, "INVALID_PARAMS", "params.rat must be 4g or 5g");
                }
            };
            match res {
                Ok(()) => {
                    guard.arm(rat, lock_rollback_timeout);
                    Response::ok(
                        req.id,
                        serde_json::to_value(guard.snapshot()).unwrap_or(Value::Null),
                    )
                }
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "confirm_lock" => {
            let confirmed = guard.confirm();
            Response::ok(req.id, serde_json::json!({ "confirmed": confirmed }))
        }
        "unlock_cell" => {
            let rat = req
                .params
                .get("rat")
                .and_then(Value::as_str)
                .unwrap_or("all")
                .to_ascii_lowercase();
            if !matches!(rat.as_str(), "4g" | "5g" | "all") {
                return Response::err(
                    req.id,
                    "INVALID_PARAMS",
                    "params.rat must be 4g, 5g, or all",
                );
            }
            match commands::unlock_cell(serial, &rat) {
                Ok(()) => {
                    guard.disarm();
                    Response::ok(req.id, serde_json::json!({ "unlocked": rat }))
                }
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "reboot_modem" => match commands::reboot_modem(serial) {
            Ok(()) => {
                guard.disarm();
                Response::ok(req.id, serde_json::json!({ "rebooting": true }))
            }
            Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
        },
        "set_qmap" => {
            let enabled = req
                .params
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            match commands::set_qmap_rule0(serial, enabled) {
                Ok(()) => Response::ok(req.id, serde_json::json!({ "enabled": enabled })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "sms_list" => match sms::list_sms(serial) {
            Ok(list) => match serde_json::to_value(list) {
                Ok(v) => Response::ok(req.id, v),
                Err(e) => Response::err(req.id, "SERIALIZE_ERROR", e.to_string()),
            },
            Err(SerialError::ModemError(ref msg))
                if state.read().unwrap().sim != Some(SimStatus::Ready)
                    || msg.contains("CMS ERROR: 310")
                    || msg.contains("CME ERROR: 10") =>
            {
                Response::err(
                    req.id,
                    "SIM_NOT_READY",
                    "SIM card is not inserted; SMS storage cannot be read",
                )
            }
            Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
        },
        "sms_send" => {
            let sim_ready = state.read().unwrap().sim == Some(SimStatus::Ready);
            if !sim_ready {
                return Response::err(
                    req.id,
                    "SIM_NOT_READY",
                    "SIM card is not ready; cannot send SMS",
                );
            }
            let to = req.params.get("to").and_then(Value::as_str).unwrap_or("").trim();
            let text = req.params.get("text").and_then(Value::as_str).unwrap_or("");
            if to.is_empty() || text.is_empty() {
                return Response::err(req.id, "INVALID_PARAMS", "missing params.to or params.text");
            }
            match sms::send_sms(serial, to, text) {
                Ok(()) => Response::ok(req.id, serde_json::json!({ "sent": true })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "sms_delete" => {
            let Some(index) = req.params.get("index").and_then(Value::as_u64) else {
                return Response::err(req.id, "INVALID_PARAMS", "missing params.index");
            };
            match sms::delete_sms(serial, index as u32) {
                Ok(()) => Response::ok(req.id, serde_json::json!({ "deleted": index })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        "at" => {
            let cmd = req
                .params
                .get("cmd")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if cmd.is_empty() {
                return Response::err(req.id, "INVALID_PARAMS", "missing params.cmd");
            }
            let timeout_ms = req
                .params
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .unwrap_or(2000)
                .clamp(100, 30_000);
            match serial.send_at(cmd, Duration::from_millis(timeout_ms)) {
                Ok(body) => Response::ok(req.id, serde_json::json!({ "response": body })),
                Err(e) => Response::err(req.id, error_code(&e), e.to_string()),
            }
        }
        other => Response::err(req.id, "UNKNOWN_METHOD", format!("unknown method: {other}")),
    }
}

fn handle_client(
    stream: UnixStream,
    state: SharedState,
    serial: SerialHandle,
    guard: Arc<LockGuard>,
    watchdog: Arc<NetworkWatchdog>,
    lock_rollback_timeout: Duration,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut writer = match stream.try_clone() {
        Ok(s) => s,
        Err(e) => {
            warn!("failed to clone unix stream: {e}");
            return;
        }
    };
    let reader = BufReader::new(stream);

    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let resp = match serde_json::from_str::<Request>(trimmed) {
            Ok(req) => handle_request(req, &state, &serial, &guard, &watchdog, lock_rollback_timeout),
            Err(e) => Response::err(None, "INVALID_JSON", e.to_string()),
        };

        let Ok(mut payload) = serde_json::to_vec(&resp) else {
            break;
        };
        payload.push(b'\n');
        if writer.write_all(&payload).is_err() || writer.flush().is_err() {
            break;
        }
    }
}

pub fn serve_forever(
    socket_path: &Path,
    state: SharedState,
    serial: SerialHandle,
    guard: Arc<LockGuard>,
    watchdog: Arc<NetworkWatchdog>,
    lock_rollback_timeout: Duration,
) -> std::io::Result<()> {
    if let Some(parent) = socket_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if socket_path.exists() {
        let _ = fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path)?;
    info!("IPC socket listening on {}", socket_path.display());

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let st = Arc::clone(&state);
                let ser = serial.clone();
                let grd = Arc::clone(&guard);
                let wd = Arc::clone(&watchdog);
                thread::spawn(move || {
                    handle_client(stream, st, ser, grd, wd, lock_rollback_timeout)
                });
            }
            Err(e) => {
                warn!("unix socket accept error: {e}");
            }
        }
    }

    Ok(())
}

pub fn call_socket(socket_path: &Path, req: &Request, timeout: Duration) -> Result<Response, String> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("failed to connect {}: {e}", socket_path.display()))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;

    let mut payload = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    payload.push(b'\n');
    stream.write_all(&payload).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("daemon closed socket without response".to_string());
    }
    serde_json::from_str::<Response>(&line).map_err(|e| format!("invalid daemon JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serial::SerialWorker;

    #[test]
    fn test_handle_status_and_validation() {
        let state = Arc::new(RwLock::new(Snapshot::default()));
        let guard = Arc::new(LockGuard::new());
        let watchdog = Arc::new(NetworkWatchdog::new(false, 3, Duration::from_secs(300), 3));
        let worker = SerialWorker::spawn("/dev/nonexistent-rm520n-test".to_string(), 115_200);
        let handle = worker.handle();
        let timeout = Duration::from_secs(120);

        let status_resp = handle_request(
            Request {
                id: Some(1),
                method: "status".to_string(),
                params: Value::Null,
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(status_resp.ok);
        assert_eq!(status_resp.id, Some(1));

        let bad_mode = handle_request(
            Request {
                id: Some(2),
                method: "set_mode".to_string(),
                params: serde_json::json!({ "mode": "INVALID" }),
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(!bad_mode.ok);
        assert_eq!(bad_mode.error.unwrap().code, "INVALID_PARAMS");

        let bad_nr5g = handle_request(
            Request {
                id: Some(5),
                method: "set_nr5g_mode".to_string(),
                params: serde_json::json!({ "mode": 9 }),
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(!bad_nr5g.ok);
        assert_eq!(bad_nr5g.error.unwrap().code, "INVALID_PARAMS");

        let bad_band = handle_request(
            Request {
                id: Some(3),
                method: "set_bands".to_string(),
                params: serde_json::json!({ "key": "bad_key", "bands": [78] }),
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(!bad_band.ok);
        assert_eq!(bad_band.error.unwrap().code, "INVALID_PARAMS");

        guard.arm("5g", Duration::from_secs(60));
        let confirm_resp = handle_request(
            Request {
                id: Some(4),
                method: "confirm_lock".to_string(),
                params: Value::Null,
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(confirm_resp.ok);
        assert_eq!(confirm_resp.data.unwrap()["confirmed"], true);
        assert!(!guard.snapshot().active);

        let sms_no_sim = handle_request(
            Request {
                id: Some(6),
                method: "sms_send".to_string(),
                params: serde_json::json!({ "to": "10086", "text": "hi" }),
            },
            &state,
            &handle,
            &guard,
            &watchdog,
            timeout,
        );
        assert!(!sms_no_sim.ok);
        assert_eq!(sms_no_sim.error.unwrap().code, "SIM_NOT_READY");

        drop(handle);
        worker.join();
    }
}
