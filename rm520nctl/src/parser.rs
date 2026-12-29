use crate::state::{
    CaCarrier, ModemInfo, NeighborCell, OperatorInfo, QmapStatus, ServingCell, SimStatus,
    TempReading,
};

/// Split a comma-separated AT response payload while respecting double quotes.
pub fn split_csv(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn opt_str(fields: &[String], idx: usize) -> Option<String> {
    fields.get(idx).and_then(|s| {
        let t = s.trim();
        if t.is_empty() || t == "-" {
            None
        } else {
            Some(t.to_string())
        }
    })
}

fn opt_u32(fields: &[String], idx: usize) -> Option<u32> {
    opt_str(fields, idx).and_then(|s| s.parse::<u32>().ok())
}

fn opt_i32(fields: &[String], idx: usize) -> Option<i32> {
    opt_str(fields, idx).and_then(|s| s.parse::<i32>().ok())
}

fn strip_prefix_payload<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let l = line.trim();
    l.strip_prefix(prefix).map(str::trim)
}

/// Parse `ATI` response into manufacturer/model/revision.
pub fn parse_ati(body: &str) -> ModemInfo {
    let mut info = ModemInfo::default();
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();

    if let Some(first) = lines.first() {
        info.manufacturer = Some((*first).to_string());
    }
    if let Some(second) = lines.get(1) {
        info.model = Some((*second).to_string());
    }
    for line in &lines {
        if let Some(rev) = line.strip_prefix("Revision:") {
            info.revision = Some(rev.trim().to_string());
        }
    }
    info
}

/// Parse `AT+CPIN?`.
pub fn parse_cpin(body: &str) -> Option<SimStatus> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+CPIN:") {
            return Some(match payload {
                "READY" => SimStatus::Ready,
                "SIM PIN" => SimStatus::SimPin,
                "SIM PUK" => SimStatus::SimPuk,
                "NOT INSERTED" => SimStatus::NotInserted,
                other => SimStatus::Other(other.to_string()),
            });
        }
    }
    None
}

/// Parse `AT+QCCID`.
pub fn parse_qccid(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QCCID:") {
            let iccid = payload.trim().trim_matches('"');
            if !iccid.is_empty() {
                return Some(iccid.to_string());
            }
        }
    }
    None
}

/// Parse `AT+COPS?`.
/// Example: `+COPS: 0,0,"CHINA MOBILE",11`
pub fn parse_cops(body: &str) -> Option<OperatorInfo> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+COPS:") {
            let f = split_csv(payload);
            return Some(OperatorInfo {
                mode: opt_u32(&f, 0).map(|v| v as u8),
                format: opt_u32(&f, 1).map(|v| v as u8),
                name: opt_str(&f, 2),
                act: opt_u32(&f, 3).map(|v| v as u8),
            });
        }
    }
    None
}

/// Parse `AT+QTEMP`.
/// Example: `+QTEMP:"mdm-q6-usr","42"`
/// Filters out inactive/disconnected RM520N-GL sensors reporting `-273` or `0`.
pub fn parse_qtemp(body: &str) -> Vec<TempReading> {
    let mut readings = Vec::new();
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QTEMP:") {
            let f = split_csv(payload);
            if let Some(sensor) = opt_str(&f, 0) {
                let celsius = opt_i32(&f, 1);
                if matches!(celsius, Some(-273) | Some(0)) {
                    continue;
                }
                readings.push(TempReading { sensor, celsius });
            }
        }
    }
    readings
}

/// Parse `AT+QENG="servingcell"` for Quectel RM520N-GL.
/// Supports `NR5G-SA`, dual-line `NR5G-NSA`, standalone `LTE`, and `SEARCH`/`LIMSRV`.
pub fn parse_serving_cell(body: &str) -> Option<ServingCell> {
    let mut lte_nsa: Option<Vec<String>> = None;
    let mut nr_nsa: Option<Vec<String>> = None;
    let mut nsa_state: Option<String> = None;

    for line in body.lines() {
        let Some(payload) = strip_prefix_payload(line, "+QENG:") else {
            continue;
        };
        let f = split_csv(payload);
        let Some(tag) = f.first().map(String::as_str) else {
            continue;
        };

        match tag {
            "servingcell" => {
                let state = opt_str(&f, 1).unwrap_or_default();
                match f.get(2).map(String::as_str) {
                    Some("NR5G-SA") => {
                        // "servingcell",state,"NR5G-SA",duplex,mcc,mnc,cell_id,pci,tac,arfcn,band,bw,rsrp,rsrq,sinr,scs,srxlev
                        return Some(ServingCell::Nr5gSa {
                            state,
                            duplex: opt_str(&f, 3),
                            mcc: opt_str(&f, 4),
                            mnc: opt_str(&f, 5),
                            cell_id: opt_str(&f, 6),
                            pci: opt_u32(&f, 7),
                            tac: opt_str(&f, 8),
                            arfcn: opt_u32(&f, 9),
                            band: opt_u32(&f, 10),
                            bandwidth: opt_u32(&f, 11),
                            rsrp: opt_i32(&f, 12),
                            rsrq: opt_i32(&f, 13),
                            sinr: opt_i32(&f, 14),
                            scs: opt_u32(&f, 15),
                            srxlev: opt_i32(&f, 16),
                        });
                    }
                    Some("LTE") => {
                        // "servingcell",state,"LTE",duplex,mcc,mnc,cell_id,pci,earfcn,band,ul_bw,dl_bw,tac,rsrp,rsrq,rssi,sinr,cqi,tx_power,srxlev
                        return Some(ServingCell::Lte {
                            state,
                            duplex: opt_str(&f, 3),
                            mcc: opt_str(&f, 4),
                            mnc: opt_str(&f, 5),
                            cell_id: opt_str(&f, 6),
                            pci: opt_u32(&f, 7),
                            earfcn: opt_u32(&f, 8),
                            band: opt_u32(&f, 9),
                            ul_bandwidth: opt_u32(&f, 10),
                            dl_bandwidth: opt_u32(&f, 11),
                            tac: opt_str(&f, 12),
                            rsrp: opt_i32(&f, 13),
                            rsrq: opt_i32(&f, 14),
                            rssi: opt_i32(&f, 15),
                            sinr: opt_i32(&f, 16),
                            cqi: opt_i32(&f, 17),
                            tx_power: opt_i32(&f, 18),
                            srxlev: opt_i32(&f, 19),
                        });
                    }
                    None => {
                        // First line of multi-line NSA response, or searching state.
                        nsa_state = Some(state);
                    }
                    Some(_) => {
                        return Some(ServingCell::Searching { state });
                    }
                }
            }
            "LTE" => {
                // Multi-line NSA anchor LTE line:
                // "LTE",duplex,mcc,mnc,cell_id,pci,earfcn,band,ul_bw,dl_bw,tac,rsrp,rsrq,rssi,sinr,cqi,tx_power,srxlev
                lte_nsa = Some(f);
            }
            "NR5G-NSA" => {
                // Multi-line NSA NR5G line:
                // "NR5G-NSA",mcc,mnc,pci,rsrp,sinr,rsrq,arfcn,band,bw,scs
                nr_nsa = Some(f);
            }
            _ => {}
        }
    }

    if let Some(nr) = nr_nsa {
        let lte = lte_nsa.as_deref();
        return Some(ServingCell::Nr5gNsa {
            lte_state: nsa_state,
            lte_mcc: lte.and_then(|f| opt_str(f, 2)),
            lte_mnc: lte.and_then(|f| opt_str(f, 3)),
            lte_cell_id: lte.and_then(|f| opt_str(f, 4)),
            lte_pci: lte.and_then(|f| opt_u32(f, 5)),
            lte_earfcn: lte.and_then(|f| opt_u32(f, 6)),
            lte_band: lte.and_then(|f| opt_u32(f, 7)),
            lte_rsrp: lte.and_then(|f| opt_i32(f, 11)),
            lte_rsrq: lte.and_then(|f| opt_i32(f, 12)),
            lte_sinr: lte.and_then(|f| opt_i32(f, 14)),
            nr_mcc: opt_str(&nr, 1),
            nr_mnc: opt_str(&nr, 2),
            nr_pci: opt_u32(&nr, 3),
            nr_rsrp: opt_i32(&nr, 4),
            nr_sinr: opt_i32(&nr, 5),
            nr_rsrq: opt_i32(&nr, 6),
            nr_arfcn: opt_u32(&nr, 7),
            nr_band: opt_u32(&nr, 8),
            nr_bandwidth: opt_u32(&nr, 9),
            nr_scs: opt_u32(&nr, 10),
        });
    }

    nsa_state.map(|state| ServingCell::Searching { state })
}

/// Parse `AT+QENG="neighbourcell"`.
pub fn parse_neighbour_cells(body: &str) -> Vec<NeighborCell> {
    let mut cells = Vec::new();
    for line in body.lines() {
        let Some(payload) = strip_prefix_payload(line, "+QENG:") else {
            continue;
        };
        let f = split_csv(payload);
        let Some(scope) = f.first() else {
            continue;
        };
        if !scope.starts_with("neighbourcell") {
            continue;
        }
        let rat = opt_str(&f, 1).unwrap_or_default();
        if rat == "LTE" {
            // "neighbourcell intra","LTE",earfcn,pcid,rsrq,rsrp,rssi,sinr,srxlev,...
            cells.push(NeighborCell {
                scope: scope.clone(),
                rat,
                arfcn: opt_u32(&f, 2),
                pci: opt_u32(&f, 3),
                rsrq: opt_i32(&f, 4),
                rsrp: opt_i32(&f, 5),
                rssi: opt_i32(&f, 6),
                sinr: opt_i32(&f, 7),
                srxlev: opt_i32(&f, 8),
            });
        } else if rat.starts_with("NR5G") {
            // "neighbourcell intra","NR5G",arfcn,pcid,rsrp,rsrq,sinr,srxlev
            cells.push(NeighborCell {
                scope: scope.clone(),
                rat,
                arfcn: opt_u32(&f, 2),
                pci: opt_u32(&f, 3),
                rsrp: opt_i32(&f, 4),
                rsrq: opt_i32(&f, 5),
                sinr: opt_i32(&f, 6),
                rssi: None,
                srxlev: opt_i32(&f, 7),
            });
        }
    }
    cells
}

/// Parse `AT+QCAINFO`.
/// Example NR5G PCC: `+QCAINFO: "PCC",504990,12,"NR5G BAND 41",822`
/// Example LTE  PCC: `+QCAINFO: "PCC",1650,100,"LTE BAND 3",1,100,-88,-10,-58,15`
/// Example LTE  SCC: `+QCAINFO: "SCC",1650,100,"LTE BAND 3",1,100,-88,-10,-58,15`
pub fn parse_qca_info(body: &str) -> Vec<CaCarrier> {
    let mut carriers = Vec::new();
    for line in body.lines() {
        let Some(payload) = strip_prefix_payload(line, "+QCAINFO:") else {
            continue;
        };
        let f = split_csv(payload);
        let Some(role) = opt_str(&f, 0) else {
            continue;
        };
        if role != "PCC" && role != "SCC" {
            continue;
        }
        let band = opt_str(&f, 3).unwrap_or_default();
        let is_nr5g_short = band.starts_with("NR5G") && f.len() <= 5;

        if is_nr5g_short {
            carriers.push(CaCarrier {
                role,
                arfcn: opt_u32(&f, 1),
                bandwidth: opt_u32(&f, 2),
                band,
                pcell_state: None,
                pci: opt_u32(&f, 4),
                rsrp: None,
                rsrq: None,
                rssi: None,
                sinr: None,
            });
        } else {
            carriers.push(CaCarrier {
                role,
                arfcn: opt_u32(&f, 1),
                bandwidth: opt_u32(&f, 2),
                band,
                pcell_state: opt_u32(&f, 4),
                pci: opt_u32(&f, 5),
                rsrp: opt_i32(&f, 6),
                rsrq: opt_i32(&f, 7),
                rssi: opt_i32(&f, 8),
                sinr: opt_i32(&f, 9),
            });
        }
    }
    carriers
}

/// Parse `AT+QNWPREFCFG="mode_pref"`.
/// Example: `+QNWPREFCFG: "mode_pref",AUTO`
pub fn parse_qnwprefcfg_mode(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QNWPREFCFG:") {
            let f = split_csv(payload);
            if f.first().map(String::as_str) == Some("mode_pref") {
                return opt_str(&f, 1);
            }
        }
    }
    None
}

/// Parse `AT+QNWPREFCFG="nr5g_disable_mode"`.
/// `0` = SA+NSA auto, `1` = disable SA (NSA only), `2` = disable NSA (SA only).
pub fn parse_nr5g_disable_mode(body: &str) -> Option<u8> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QNWPREFCFG:") {
            let f = split_csv(payload);
            if f.first().map(String::as_str) == Some("nr5g_disable_mode") {
                return opt_u32(&f, 1).and_then(|v| if v <= 2 { Some(v as u8) } else { None });
            }
        }
    }
    None
}

/// Parse `AT+CNUM` (subscriber phone number stored on SIM).
/// Example: `+CNUM: "","+8613800138000",145`
pub fn parse_cnum(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+CNUM:") {
            let f = split_csv(payload);
            if let Some(num) = opt_str(&f, 1) {
                return Some(num);
            }
        }
    }
    None
}

/// Parse `AT+QNWPREFCFG="<key>"` band list (colon-separated numbers).
/// Example: `+QNWPREFCFG: "nr5g_band",1:3:28:41:78:79`
pub fn parse_qnwprefcfg_bands(body: &str, key: &str) -> Vec<u32> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QNWPREFCFG:") {
            let f = split_csv(payload);
            if f.first().map(String::as_str) == Some(key) {
                if let Some(list) = opt_str(&f, 1) {
                    return list
                        .split(':')
                        .filter_map(|s| s.trim().parse::<u32>().ok())
                        .collect();
                }
            }
        }
    }
    Vec::new()
}

/// Parse `AT+QCFG="usbnet"`.
/// Example: `+QCFG: "usbnet",0`
pub fn parse_usbnet(body: &str) -> Option<u32> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QCFG:") {
            let f = split_csv(payload);
            if f.first().map(String::as_str) == Some("usbnet") {
                return opt_u32(&f, 1);
            }
        }
    }
    None
}

/// Parse `AT+QCFG="data_interface"`.
/// Example: `+QCFG: "data_interface",1,0` (`0` = USB, `1` = PCIe)
pub fn parse_data_interface(body: &str) -> Option<u32> {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QCFG:") {
            let f = split_csv(payload);
            if f.first().map(String::as_str) == Some("data_interface") {
                return opt_u32(&f, 1);
            }
        }
    }
    None
}

/// Parse `AT+QMAP="mpdn_rule"` (rule 0).
/// Example: `+QMAP: "MPDN_rule",0,1,0,0,1` (`rule_num,cid,vlan_id,ippt_mode,auto_connect`)
pub fn parse_qmap_mpdn_rule0(body: &str, out: &mut QmapStatus) {
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QMAP:") {
            let f = split_csv(payload);
            let is_mpdn = f
                .first()
                .map(|s| s.eq_ignore_ascii_case("MPDN_rule"))
                .unwrap_or(false);
            if is_mpdn && opt_u32(&f, 1) == Some(0) {
                let cid = opt_u32(&f, 2);
                let ippt_mode = opt_u32(&f, 4);
                let auto_connect = opt_u32(&f, 5);
                out.rule0_cid = cid;
                out.rule0_ippt_mode = ippt_mode;
                out.rule0_auto_connect = auto_connect;
                out.rule0_enabled = cid.unwrap_or(0) > 0 && auto_connect == Some(1);
                return;
            }
        }
    }
}

/// Parse `AT+QMAP="wwan"`.
/// Example:
/// `+QMAP: "WWAN",1,1,"IPV4","10.1.142.73"`
/// `+QMAP: "WWAN",1,1,"IPV6","240e:471:e00:15a6:e97a:d5c0:c263:4ee"`
pub fn parse_qmap_wwan(body: &str, out: &mut QmapStatus) {
    out.wwan_connected = false;
    out.wwan_ipv4 = None;
    out.wwan_ipv6 = None;
    for line in body.lines() {
        if let Some(payload) = strip_prefix_payload(line, "+QMAP:") {
            let f = split_csv(payload);
            let is_wwan = f
                .first()
                .map(|s| s.eq_ignore_ascii_case("WWAN"))
                .unwrap_or(false);
            if !is_wwan {
                continue;
            }
            let connected = opt_u32(&f, 1) == Some(1);
            let proto = f.get(3).map(|s| s.to_ascii_uppercase());
            let addr = opt_str(&f, 4);
            if connected {
                out.wwan_connected = true;
            }
            match proto.as_deref() {
                Some("IPV4") => {
                    if let Some(ip) = addr.filter(|s| s != "0.0.0.0") {
                        out.wwan_ipv4 = Some(ip);
                    }
                }
                Some("IPV6") => {
                    if let Some(ip) = addr.filter(|s| s != "0:0:0:0:0:0:0:0") {
                        out.wwan_ipv6 = Some(ip);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ati() {
        let sample = "Quectel\nRM520N-GL\nRevision: RM520NGLAAR01A08M4G";
        let info = parse_ati(sample);
        assert_eq!(info.manufacturer.as_deref(), Some("Quectel"));
        assert_eq!(info.model.as_deref(), Some("RM520N-GL"));
        assert_eq!(info.revision.as_deref(), Some("RM520NGLAAR01A08M4G"));
    }

    #[test]
    fn test_parse_cpin_and_qccid_and_cops() {
        assert_eq!(parse_cpin("+CPIN: READY"), Some(SimStatus::Ready));
        assert_eq!(parse_cpin("+CPIN: SIM PIN"), Some(SimStatus::SimPin));
        assert_eq!(
            parse_qccid("+QCCID: 89860012345678901234"),
            Some("89860012345678901234".to_string())
        );
        let op = parse_cops("+COPS: 0,0,\"CHINA MOBILE\",11").unwrap();
        assert_eq!(op.name.as_deref(), Some("CHINA MOBILE"));
        assert_eq!(op.act, Some(11));
    }

    #[test]
    fn test_parse_qtemp() {
        let sample = "\
+QTEMP:\"modem-lte-sub6-pa1\",\"47\"
+QTEMP:\"modem-sdr0-pa0\",\"0\"
+QTEMP:\"modem-mmw0\",\"-273\"
+QTEMP:\"mdmq6-0-usr\",\"47\"
+QTEMP:\"modem-ambient-usr\",\"49\"";
        let temps = parse_qtemp(sample);
        assert_eq!(temps.len(), 3);
        assert_eq!(temps[0].sensor, "modem-lte-sub6-pa1");
        assert_eq!(temps[0].celsius, Some(47));
        assert_eq!(temps[1].sensor, "mdmq6-0-usr");
        assert_eq!(temps[1].celsius, Some(47));
        assert_eq!(temps[2].sensor, "modem-ambient-usr");
        assert_eq!(temps[2].celsius, Some(49));
    }

    #[test]
    fn test_parse_cops_unregistered() {
        let op = parse_cops("+COPS: 0").unwrap();
        assert_eq!(op.mode, Some(0));
        assert_eq!(op.name, None);
        assert_eq!(op.act, None);
    }

    #[test]
    fn test_parse_real_c8_668gl_samples() {
        let ati = "Quectel\nRM520N-GL\nRevision: RM520NGLAAR03A04M4G";
        let info = parse_ati(ati);
        assert_eq!(info.revision.as_deref(), Some("RM520NGLAAR03A04M4G"));

        let serving = "+QENG: \"servingcell\",\"LIMSRV\",\"NR5G-SA\",\"TDD\",460,00,B0064406F,822,120012,504990,41,12,-60,-10,30,1,59";
        match parse_serving_cell(serving).unwrap() {
            ServingCell::Nr5gSa {
                state,
                cell_id,
                pci,
                arfcn,
                band,
                rsrp,
                rsrq,
                sinr,
                ..
            } => {
                assert_eq!(state, "LIMSRV");
                assert_eq!(cell_id.as_deref(), Some("B0064406F"));
                assert_eq!(pci, Some(822));
                assert_eq!(arfcn, Some(504990));
                assert_eq!(band, Some(41));
                assert_eq!(rsrp, Some(-60));
                assert_eq!(rsrq, Some(-10));
                assert_eq!(sinr, Some(30));
            }
            other => panic!("expected Nr5gSa, got {other:?}"),
        }

        assert_eq!(parse_data_interface("+QCFG: \"data_interface\",1,0"), Some(1));
        assert_eq!(parse_usbnet("+QCFG: \"usbnet\",0"), Some(0));
        assert_eq!(
            parse_nr5g_disable_mode("+QNWPREFCFG: \"nr5g_disable_mode\",2"),
            Some(2)
        );
        assert_eq!(
            parse_cnum("+CNUM: \"\",\"+8613800138000\",145"),
            Some("+8613800138000".to_string())
        );
        assert_eq!(parse_cnum(""), None);
    }

    #[test]
    fn test_parse_qmap_status() {
        let mut q = QmapStatus::default();
        parse_qmap_mpdn_rule0(
            "+QMAP: \"MPDN_rule\",0,1,0,0,1\n+QMAP: \"MPDN_rule\",1,0,0,0,0",
            &mut q,
        );
        assert!(q.rule0_enabled);
        assert_eq!(q.rule0_cid, Some(1));
        assert_eq!(q.rule0_ippt_mode, Some(0));
        assert_eq!(q.rule0_auto_connect, Some(1));

        parse_qmap_wwan(
            "+QMAP: \"WWAN\",1,1,\"IPV4\",\"10.1.142.73\"\n+QMAP: \"WWAN\",1,1,\"IPV6\",\"240e:471:e00:15a6::1\"",
            &mut q,
        );
        assert!(q.wwan_connected);
        assert_eq!(q.wwan_ipv4.as_deref(), Some("10.1.142.73"));
        assert_eq!(q.wwan_ipv6.as_deref(), Some("240e:471:e00:15a6::1"));

        parse_qmap_wwan(
            "+QMAP: \"WWAN\",0,1,\"IPV4\",\"0.0.0.0\"\n+QMAP: \"WWAN\",0,1,\"IPV6\",\"0:0:0:0:0:0:0:0\"",
            &mut q,
        );
        assert!(!q.wwan_connected);
        assert_eq!(q.wwan_ipv4, None);
        assert_eq!(q.wwan_ipv6, None);
    }

    #[test]
    fn test_parse_serving_cell_nr5g_sa() {
        let sample =
            "+QENG: \"servingcell\",\"NOCONN\",\"NR5G-SA\",\"TDD\",460,00,000012345,123,4600,627264,78,12,-85,-11,25,1,30";
        let cell = parse_serving_cell(sample).unwrap();
        assert_eq!(
            cell,
            ServingCell::Nr5gSa {
                state: "NOCONN".to_string(),
                duplex: Some("TDD".to_string()),
                mcc: Some("460".to_string()),
                mnc: Some("00".to_string()),
                cell_id: Some("000012345".to_string()),
                pci: Some(123),
                tac: Some("4600".to_string()),
                arfcn: Some(627264),
                band: Some(78),
                bandwidth: Some(12),
                rsrp: Some(-85),
                rsrq: Some(-11),
                sinr: Some(25),
                scs: Some(1),
                srxlev: Some(30),
            }
        );
    }

    #[test]
    fn test_parse_serving_cell_nr5g_nsa() {
        let sample = "\
+QENG: \"servingcell\",\"NOCONN\"
+QENG: \"LTE\",\"FDD\",460,01,1234567,100,1650,3,5,5,1234,-88,-10,-58,15,0,23,42
+QENG: \"NR5G-NSA\",460,01,654,-82,18,-10,627264,78,12,1";
        let cell = parse_serving_cell(sample).unwrap();
        match cell {
            ServingCell::Nr5gNsa {
                lte_state,
                lte_band,
                lte_pci,
                lte_rsrp,
                nr_pci,
                nr_band,
                nr_arfcn,
                nr_rsrp,
                nr_sinr,
                nr_rsrq,
                ..
            } => {
                assert_eq!(lte_state.as_deref(), Some("NOCONN"));
                assert_eq!(lte_band, Some(3));
                assert_eq!(lte_pci, Some(100));
                assert_eq!(lte_rsrp, Some(-88));
                assert_eq!(nr_pci, Some(654));
                assert_eq!(nr_band, Some(78));
                assert_eq!(nr_arfcn, Some(627264));
                assert_eq!(nr_rsrp, Some(-82));
                assert_eq!(nr_sinr, Some(18));
                assert_eq!(nr_rsrq, Some(-10));
            }
            other => panic!("expected Nr5gNsa, got {other:?}"),
        }
    }

    #[test]
    fn test_parse_serving_cell_lte() {
        let sample =
            "+QENG: \"servingcell\",\"NOCONN\",\"LTE\",\"FDD\",460,01,1234567,100,1650,3,5,5,1234,-88,-10,-58,15,0,23,42";
        let cell = parse_serving_cell(sample).unwrap();
        match cell {
            ServingCell::Lte { band, pci, earfcn, rsrp, sinr, .. } => {
                assert_eq!(band, Some(3));
                assert_eq!(pci, Some(100));
                assert_eq!(earfcn, Some(1650));
                assert_eq!(rsrp, Some(-88));
                assert_eq!(sinr, Some(15));
            }
            other => panic!("expected Lte, got {other:?}"),
        }
    }

    #[test]
    fn test_parse_serving_cell_searching() {
        let sample = "+QENG: \"servingcell\",\"SEARCH\"";
        assert_eq!(
            parse_serving_cell(sample),
            Some(ServingCell::Searching {
                state: "SEARCH".to_string()
            })
        );
    }

    #[test]
    fn test_parse_neighbour_cells() {
        let sample = "\
+QENG: \"neighbourcell intra\",\"LTE\",1650,101,-12,-95,-65,8,20
+QENG: \"neighbourcell intra\",\"NR5G\",627264,124,-91,-12,15,22";
        let cells = parse_neighbour_cells(sample);
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].rat, "LTE");
        assert_eq!(cells[0].pci, Some(101));
        assert_eq!(cells[0].rsrp, Some(-95));
        assert_eq!(cells[1].rat, "NR5G");
        assert_eq!(cells[1].pci, Some(124));
        assert_eq!(cells[1].rsrp, Some(-91));
    }

    #[test]
    fn test_parse_qca_info() {
        let sample = "\
+QCAINFO: \"PCC\",627264,12,\"NR5G BAND 78\",1,123,-85,-11,-85,25
+QCAINFO: \"SCC\",1650,100,\"LTE BAND 3\",1,100,-88,-10,-58,15
+QCAINFO: \"PCC\",504990,12,\"NR5G BAND 41\",822";
        let cas = parse_qca_info(sample);
        assert_eq!(cas.len(), 3);
        assert_eq!(cas[0].role, "PCC");
        assert_eq!(cas[0].band, "NR5G BAND 78");
        assert_eq!(cas[0].pci, Some(123));
        assert_eq!(cas[1].role, "SCC");
        assert_eq!(cas[1].band, "LTE BAND 3");
        assert_eq!(cas[1].pci, Some(100));
        assert_eq!(cas[2].role, "PCC");
        assert_eq!(cas[2].band, "NR5G BAND 41");
        assert_eq!(cas[2].pci, Some(822));
        assert_eq!(cas[2].pcell_state, None);
    }

    #[test]
    fn test_parse_qnwprefcfg_and_usbnet() {
        assert_eq!(
            parse_qnwprefcfg_mode("+QNWPREFCFG: \"mode_pref\",NR5G"),
            Some("NR5G".to_string())
        );
        assert_eq!(
            parse_qnwprefcfg_bands("+QNWPREFCFG: \"nr5g_band\",1:3:28:41:78:79", "nr5g_band"),
            vec![1, 3, 28, 41, 78, 79]
        );
        assert_eq!(parse_usbnet("+QCFG: \"usbnet\",2"), Some(2));
    }
}
