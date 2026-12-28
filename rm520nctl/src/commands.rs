use crate::parser;
use crate::serial::{SerialError, SerialHandle};
use crate::state::{BandConfig, NeighborCell, SimStatus, Snapshot};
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

pub fn get_band_config(serial: &SerialHandle) -> Result<BandConfig, SerialError> {
    let mut cfg = BandConfig::default();

    let mode_body = serial.send_at("AT+QNWPREFCFG=\"mode_pref\"", DEFAULT_TIMEOUT)?;
    cfg.mode_pref = parser::parse_qnwprefcfg_mode(&mode_body);

    if let Ok(body) = serial.send_at("AT+QNWPREFCFG=\"lte_band\"", DEFAULT_TIMEOUT) {
        cfg.lte_bands = parser::parse_qnwprefcfg_bands(&body, "lte_band");
    }
    if let Ok(body) = serial.send_at("AT+QNWPREFCFG=\"nr5g_band\"", DEFAULT_TIMEOUT) {
        cfg.nr5g_sa_bands = parser::parse_qnwprefcfg_bands(&body, "nr5g_band");
    }
    if let Ok(body) = serial.send_at("AT+QNWPREFCFG=\"nsa_nr5g_band\"", DEFAULT_TIMEOUT) {
        cfg.nr5g_nsa_bands = parser::parse_qnwprefcfg_bands(&body, "nsa_nr5g_band");
    }

    Ok(cfg)
}

pub fn validate_mode(mode: &str) -> Result<String, String> {
    let m = mode.trim().to_ascii_uppercase();
    if m.is_empty() {
        return Err("mode cannot be empty".to_string());
    }
    let valid_parts = ["AUTO", "LTE", "NR5G", "WCDMA"];
    for part in m.split(':') {
        if !valid_parts.contains(&part) {
            return Err(format!("unsupported mode token: {part}"));
        }
    }
    Ok(m)
}

pub fn format_band_list(bands: &[u32]) -> Result<String, String> {
    if bands.is_empty() {
        return Err("band list cannot be empty".to_string());
    }
    let mut sorted = bands.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    Ok(sorted
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(":"))
}

pub fn set_mode(serial: &SerialHandle, mode: &str) -> Result<String, SerialError> {
    let cmd = format!("AT+QNWPREFCFG=\"mode_pref\",{mode}");
    serial.send_at(cmd, DEFAULT_TIMEOUT)?;
    Ok(mode.to_string())
}

pub fn set_bands(serial: &SerialHandle, key: &str, band_list: &str) -> Result<(), SerialError> {
    let cmd = format!("AT+QNWPREFCFG=\"{key}\",{band_list}");
    serial.send_at(cmd, DEFAULT_TIMEOUT)?;
    Ok(())
}

pub fn lock_cell_4g(serial: &SerialHandle, earfcn: u32, pci: u32) -> Result<(), SerialError> {
    let cmd = format!("AT+QNWLOCK=\"common/4g\",1,{earfcn},{pci}");
    serial.send_at(cmd, DEFAULT_TIMEOUT)?;
    Ok(())
}

pub fn lock_cell_5g(
    serial: &SerialHandle,
    pci: u32,
    arfcn: u32,
    scs: u32,
    band: u32,
) -> Result<(), SerialError> {
    let cmd = format!("AT+QNWLOCK=\"common/5g\",{pci},{arfcn},{scs},{band}");
    serial.send_at(cmd, DEFAULT_TIMEOUT)?;
    Ok(())
}

pub fn unlock_cell(serial: &SerialHandle, rat: &str) -> Result<(), SerialError> {
    match rat {
        "4g" => {
            serial.send_at("AT+QNWLOCK=\"common/4g\",0", DEFAULT_TIMEOUT)?;
            Ok(())
        }
        "5g" => {
            serial.send_at("AT+QNWLOCK=\"common/5g\",0", DEFAULT_TIMEOUT)?;
            Ok(())
        }
        "all" => {
            let r4 = serial.send_at("AT+QNWLOCK=\"common/4g\",0", DEFAULT_TIMEOUT);
            let r5 = serial.send_at("AT+QNWLOCK=\"common/5g\",0", DEFAULT_TIMEOUT);
            if r4.is_ok() || r5.is_ok() {
                Ok(())
            } else {
                r5.map(|_| ())
            }
        }
        other => Err(SerialError::ModemError(format!("invalid rat: {other}"))),
    }
}

pub fn reboot_modem(serial: &SerialHandle) -> Result<(), SerialError> {
    serial.send_at("AT+CFUN=1,1", Duration::from_secs(5))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_mode() {
        assert_eq!(validate_mode("auto").unwrap(), "AUTO");
        assert_eq!(validate_mode("lte:nr5g").unwrap(), "LTE:NR5G");
        assert!(validate_mode("").is_err());
        assert!(validate_mode("GSM").is_err());
    }

    #[test]
    fn test_format_band_list() {
        assert_eq!(format_band_list(&[78, 41, 78, 1]).unwrap(), "1:41:78");
        assert!(format_band_list(&[]).is_err());
    }
}
