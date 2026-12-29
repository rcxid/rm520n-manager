use crate::parser;
use crate::serial::{SerialError, SerialHandle};
use crate::state::{BandConfig, NeighborCell, SimStatus, Snapshot};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_LTE_BANDS: &str =
    "1:2:3:4:5:7:8:12:13:14:17:18:19:20:25:26:28:29:30:32:34:38:39:40:41:42:43:46:48:66:71";
pub const DEFAULT_NR5G_SA_BANDS: &str =
    "1:2:3:5:7:8:12:13:14:18:20:25:26:28:29:30:38:40:41:48:66:70:71:75:76:77:78:79";
pub const DEFAULT_NR5G_NSA_BANDS: &str = "0";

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
        if snap.modem.phone.is_none() {
            if let Ok(body) = serial.send_at("AT+CNUM", DEFAULT_TIMEOUT) {
                snap.modem.phone = parser::parse_cnum(&body);
            }
        }
    } else {
        snap.modem.phone = None;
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

    if let Ok(body) = serial.send_at("AT+QMAP=\"mpdn_rule\"", DEFAULT_TIMEOUT) {
        parser::parse_qmap_mpdn_rule0(&body, &mut snap.qmap);
    }
    if let Ok(body) = serial.send_at("AT+QMAP=\"wwan\"", DEFAULT_TIMEOUT) {
        parser::parse_qmap_wwan(&body, &mut snap.qmap);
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

    if let Ok(body) = serial.send_at("AT+QNWPREFCFG=\"nr5g_disable_mode\"", DEFAULT_TIMEOUT) {
        cfg.nr5g_disable_mode = parser::parse_nr5g_disable_mode(&body);
    }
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

pub fn set_nr5g_mode(serial: &SerialHandle, mode: u8) -> Result<u8, SerialError> {
    if mode > 2 {
        return Err(SerialError::ModemError(format!(
            "invalid nr5g_disable_mode: {mode} (expected 0, 1, or 2)"
        )));
    }
    let cmd = format!("AT+QNWPREFCFG=\"nr5g_disable_mode\",{mode}");
    serial.send_at(cmd, DEFAULT_TIMEOUT)?;
    Ok(mode)
}

pub fn default_bands(key: &str) -> Result<&'static str, String> {
    match key {
        "lte_band" => Ok(DEFAULT_LTE_BANDS),
        "nr5g_band" => Ok(DEFAULT_NR5G_SA_BANDS),
        "nsa_nr5g_band" => Ok(DEFAULT_NR5G_NSA_BANDS),
        other => Err(format!("invalid band key: {other}")),
    }
}

pub fn probe_ping(target: &str) -> bool {
    Command::new("ping")
        .args(["-c", "1", "-W", "2", target])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn restart_interfaces(ifaces: &[String]) {
    for iface in ifaces {
        if iface.is_empty()
            || !iface
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        let _ = Command::new("/sbin/ifup").arg(iface).status();
    }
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

/// Enable or disable QMAP MPDN rule 0 (PDP 1 auto-connect in NAT mode over PCIe/eth1).
pub fn set_qmap_rule0(serial: &SerialHandle, enabled: bool) -> Result<(), SerialError> {
    let cmd = if enabled {
        "AT+QMAP=\"mpdn_rule\",0,1,0,0,1"
    } else {
        "AT+QMAP=\"mpdn_rule\",0,0,0,0,0"
    };
    serial.send_at(cmd, Duration::from_secs(5))?;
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

    #[test]
    fn test_default_bands() {
        assert!(default_bands("lte_band").unwrap().contains("41"));
        assert!(default_bands("nr5g_band").unwrap().contains("78"));
        assert_eq!(default_bands("nsa_nr5g_band").unwrap(), "0");
        assert!(default_bands("bad").is_err());
    }
}
