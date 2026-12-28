use crate::parser;
use crate::serial::{SerialError, SerialHandle};
use crate::state::{NeighborCell, SimStatus, Snapshot};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
const NEIGHBOR_TIMEOUT: Duration = Duration::from_secs(5);

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn first_nonempty_line(body: &str) -> Option<String> {
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// Collect a fresh modem status snapshot from the serial worker.
/// Static modem identity fields are cached across polls once fetched.
pub fn collect_snapshot(serial: &SerialHandle, prev: &Snapshot) -> Snapshot {
    let mut snap = prev.clone();
    snap.updated_at_unix = Some(now_unix_secs());

    // Quick liveness check & identity fetch
    let ati_res = serial.send_at("ATI", DEFAULT_TIMEOUT);
    match ati_res {
        Ok(body) => {
            snap.connected = true;
            snap.last_error = None;
            if snap.modem.model.is_none() || snap.modem.revision.is_none() {
                let info = parser::parse_ati(&body);
                snap.modem.manufacturer = info.manufacturer.or(snap.modem.manufacturer);
                snap.modem.model = info.model.or(snap.modem.model);
                snap.modem.revision = info.revision.or(snap.modem.revision);
            }
        }
        Err(e) => {
            snap.connected = false;
            snap.last_error = Some(e.to_string());
            return snap;
        }
    }

    if snap.modem.imei.is_none() {
        if let Ok(body) = serial.send_at("AT+CGSN", DEFAULT_TIMEOUT) {
            snap.modem.imei = first_nonempty_line(&body);
        }
    }

    // SIM status
    match serial.send_at("AT+CPIN?", DEFAULT_TIMEOUT) {
        Ok(body) => {
            snap.sim = parser::parse_cpin(&body);
        }
        Err(SerialError::ModemError(ref msg)) if msg.contains("CME ERROR: 10") => {
            snap.sim = Some(SimStatus::NotInserted);
            snap.modem.imsi = None;
            snap.modem.iccid = None;
        }
        Err(e) => {
            snap.last_error = Some(e.to_string());
        }
    }

    if snap.sim == Some(SimStatus::Ready) {
        if snap.modem.imsi.is_none() {
            if let Ok(body) = serial.send_at("AT+CIMI", DEFAULT_TIMEOUT) {
                snap.modem.imsi = first_nonempty_line(&body);
            }
        }
        if snap.modem.iccid.is_none() {
            if let Ok(body) = serial.send_at("AT+QCCID", DEFAULT_TIMEOUT) {
                snap.modem.iccid = parser::parse_qccid(&body);
            }
        }
    }

    if let Ok(body) = serial.send_at("AT+COPS?", DEFAULT_TIMEOUT) {
        snap.operator = parser::parse_cops(&body);
    }

    if let Ok(body) = serial.send_at("AT+QENG=\"servingcell\"", DEFAULT_TIMEOUT) {
        snap.serving_cell = parser::parse_serving_cell(&body);
    }

    if let Ok(body) = serial.send_at("AT+QCAINFO", DEFAULT_TIMEOUT) {
        snap.ca_carriers = parser::parse_qca_info(&body);
    }

    if let Ok(body) = serial.send_at("AT+QTEMP", DEFAULT_TIMEOUT) {
        snap.temperatures = parser::parse_qtemp(&body);
    }

    if snap.usbnet.is_none() {
        if let Ok(body) = serial.send_at("AT+QCFG=\"usbnet\"", DEFAULT_TIMEOUT) {
            snap.usbnet = parser::parse_usbnet(&body);
        }
    }

    if snap.data_interface.is_none() {
        if let Ok(body) = serial.send_at("AT+QCFG=\"data_interface\"", DEFAULT_TIMEOUT) {
            snap.data_interface = parser::parse_data_interface(&body);
        }
    }

    snap
}

pub fn query_neighbors(serial: &SerialHandle) -> Result<Vec<NeighborCell>, SerialError> {
    let body = serial.send_at("AT+QENG=\"neighbourcell\"", NEIGHBOR_TIMEOUT)?;
    Ok(parser::parse_neighbour_cells(&body))
}
