use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ModemInfo {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub revision: Option<String>,
    pub imei: Option<String>,
    pub imsi: Option<String>,
    pub iccid: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SimStatus {
    Ready,
    SimPin,
    SimPuk,
    NotInserted,
    Other(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct OperatorInfo {
    pub mode: Option<u8>,
    pub format: Option<u8>,
    pub name: Option<String>,
    pub act: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "rat", rename_all = "snake_case")]
pub enum ServingCell {
    Nr5gSa {
        state: String,
        duplex: Option<String>,
        mcc: Option<String>,
        mnc: Option<String>,
        cell_id: Option<String>,
        pci: Option<u32>,
        tac: Option<String>,
        arfcn: Option<u32>,
        band: Option<u32>,
        bandwidth: Option<u32>,
        rsrp: Option<i32>,
        rsrq: Option<i32>,
        sinr: Option<i32>,
        scs: Option<u32>,
        srxlev: Option<i32>,
    },
    Nr5gNsa {
        lte_state: Option<String>,
        lte_mcc: Option<String>,
        lte_mnc: Option<String>,
        lte_cell_id: Option<String>,
        lte_pci: Option<u32>,
        lte_earfcn: Option<u32>,
        lte_band: Option<u32>,
        lte_rsrp: Option<i32>,
        lte_rsrq: Option<i32>,
        lte_sinr: Option<i32>,
        nr_mcc: Option<String>,
        nr_mnc: Option<String>,
        nr_pci: Option<u32>,
        nr_rsrp: Option<i32>,
        nr_sinr: Option<i32>,
        nr_rsrq: Option<i32>,
        nr_arfcn: Option<u32>,
        nr_band: Option<u32>,
        nr_bandwidth: Option<u32>,
        nr_scs: Option<u32>,
    },
    Lte {
        state: String,
        duplex: Option<String>,
        mcc: Option<String>,
        mnc: Option<String>,
        cell_id: Option<String>,
        pci: Option<u32>,
        earfcn: Option<u32>,
        band: Option<u32>,
        ul_bandwidth: Option<u32>,
        dl_bandwidth: Option<u32>,
        tac: Option<String>,
        rsrp: Option<i32>,
        rsrq: Option<i32>,
        rssi: Option<i32>,
        sinr: Option<i32>,
        cqi: Option<i32>,
        tx_power: Option<i32>,
        srxlev: Option<i32>,
    },
    Searching {
        state: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaCarrier {
    /// "PCC" or "SCC"
    pub role: String,
    pub arfcn: Option<u32>,
    pub bandwidth: Option<u32>,
    pub band: String,
    pub pcell_state: Option<u32>,
    pub pci: Option<u32>,
    pub rsrp: Option<i32>,
    pub rsrq: Option<i32>,
    pub rssi: Option<i32>,
    pub sinr: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NeighborCell {
    pub scope: String,
    pub rat: String,
    pub arfcn: Option<u32>,
    pub pci: Option<u32>,
    pub rsrp: Option<i32>,
    pub rsrq: Option<i32>,
    pub rssi: Option<i32>,
    pub sinr: Option<i32>,
    pub srxlev: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TempReading {
    pub sensor: String,
    pub celsius: Option<i32>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BandConfig {
    pub mode_pref: Option<String>,
    /// `0` = SA+NSA auto, `1` = NSA only (disable SA), `2` = SA only (disable NSA)
    pub nr5g_disable_mode: Option<u8>,
    pub lte_bands: Vec<u32>,
    pub nr5g_sa_bands: Vec<u32>,
    pub nr5g_nsa_bands: Vec<u32>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WatchdogState {
    pub enabled: bool,
    pub consecutive_failures: u32,
    pub reboots_used: u32,
    pub last_action: Option<String>,
    pub last_action_at_unix: Option<u64>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LockGuardState {
    pub active: bool,
    pub remaining_secs: Option<u64>,
    pub target_rat: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct QmapStatus {
    /// Rule 0 enabled (`cid > 0 && auto_connect == 1`)
    pub rule0_enabled: bool,
    pub rule0_cid: Option<u32>,
    pub rule0_ippt_mode: Option<u32>,
    pub rule0_auto_connect: Option<u32>,
    pub wwan_connected: bool,
    pub wwan_ipv4: Option<String>,
    pub wwan_ipv6: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub connected: bool,
    pub updated_at_unix: Option<u64>,
    pub last_error: Option<String>,
    pub modem: ModemInfo,
    pub sim: Option<SimStatus>,
    pub operator: Option<OperatorInfo>,
    pub serving_cell: Option<ServingCell>,
    pub ca_carriers: Vec<CaCarrier>,
    pub temperatures: Vec<TempReading>,
    pub usbnet: Option<u32>,
    /// `0` = USB, `1` = PCIe (e.g. C8-668GL routes PCIe to `eth1`)
    pub data_interface: Option<u32>,
    pub qmap: QmapStatus,
    pub lock_guard: LockGuardState,
    pub watchdog: WatchdogState,
}
