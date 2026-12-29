use crate::commands;
use crate::state::{LockGuardState, WatchdogState};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct GuardInner {
    deadline: Option<Instant>,
    target_rat: Option<String>,
}

/// Manages the auto-rollback countdown after a cell-lock operation.
#[derive(Debug, Default)]
pub struct LockGuard {
    inner: Mutex<GuardInner>,
}

impl LockGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn arm(&self, rat: impl Into<String>, timeout: Duration) {
        let mut inner = self.inner.lock().unwrap();
        inner.deadline = Some(Instant::now() + timeout);
        inner.target_rat = Some(rat.into());
    }

    pub fn confirm(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let was_active = inner.deadline.is_some();
        inner.deadline = None;
        inner.target_rat = None;
        was_active
    }

    pub fn disarm(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.deadline = None;
        inner.target_rat = None;
    }

    pub fn snapshot(&self) -> LockGuardState {
        let inner = self.inner.lock().unwrap();
        match inner.deadline {
            Some(deadline) => {
                let remaining = deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs();
                LockGuardState {
                    active: true,
                    remaining_secs: Some(remaining),
                    target_rat: inner.target_rat.clone(),
                }
            }
            None => LockGuardState::default(),
        }
    }

    /// If the countdown has expired, disarms the guard and returns the locked RAT.
    pub fn take_if_expired(&self) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(deadline) = inner.deadline {
            if Instant::now() >= deadline {
                inner.deadline = None;
                return inner.target_rat.take();
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogAction {
    None,
    RestartInterfaces,
    RebootModem,
    Exhausted,
}

#[derive(Debug)]
struct WatchdogInner {
    enabled: bool,
    fail_threshold: u32,
    cooldown: Duration,
    max_reboots: u32,
    consecutive_failures: u32,
    iface_restarted: bool,
    reboots_used: u32,
    last_reboot: Option<Instant>,
    last_action: Option<String>,
    last_action_at_unix: Option<u64>,
}

/// Two-tier network connectivity recovery state machine:
/// 1) Restart configured 5G interfaces when SIM is ready.
/// 2) Soft-reboot modem (with cooldown and max-reboot limit) if still offline.
#[derive(Debug)]
pub struct NetworkWatchdog {
    inner: Mutex<WatchdogInner>,
}

impl NetworkWatchdog {
    pub fn new(enabled: bool, fail_threshold: u32, cooldown: Duration, max_reboots: u32) -> Self {
        Self {
            inner: Mutex::new(WatchdogInner {
                enabled,
                fail_threshold: fail_threshold.max(1),
                cooldown,
                max_reboots,
                consecutive_failures: 0,
                iface_restarted: false,
                reboots_used: 0,
                last_reboot: None,
                last_action: None,
                last_action_at_unix: None,
            }),
        }
    }

    pub fn record_success(&self) {
        let mut s = self.inner.lock().unwrap();
        if s.consecutive_failures > 0 || s.iface_restarted || s.reboots_used > 0 {
            s.consecutive_failures = 0;
            s.iface_restarted = false;
            s.reboots_used = 0;
            s.last_action = Some("recovered".to_string());
            s.last_action_at_unix = Some(commands::now_unix_secs());
        }
    }

    pub fn record_failure(&self, sim_ready: bool) -> WatchdogAction {
        let mut s = self.inner.lock().unwrap();
        if !s.enabled {
            return WatchdogAction::None;
        }
        s.consecutive_failures = s.consecutive_failures.saturating_add(1);
        if s.consecutive_failures < s.fail_threshold {
            return WatchdogAction::None;
        }

        if s.reboots_used >= s.max_reboots && s.max_reboots > 0 {
            s.last_action = Some("max_reboots_reached".to_string());
            s.last_action_at_unix = Some(commands::now_unix_secs());
            return WatchdogAction::Exhausted;
        }

        if sim_ready && !s.iface_restarted {
            s.iface_restarted = true;
            s.last_action = Some("restart_interfaces".to_string());
            s.last_action_at_unix = Some(commands::now_unix_secs());
            return WatchdogAction::RestartInterfaces;
        }

        if s.reboots_used >= s.max_reboots {
            s.last_action = Some("max_reboots_reached".to_string());
            s.last_action_at_unix = Some(commands::now_unix_secs());
            return WatchdogAction::Exhausted;
        }

        if let Some(last) = s.last_reboot {
            if Instant::now().saturating_duration_since(last) < s.cooldown {
                return WatchdogAction::None;
            }
        }

        s.reboots_used += 1;
        s.iface_restarted = false;
        s.last_reboot = Some(Instant::now());
        s.last_action = Some("reboot_modem".to_string());
        s.last_action_at_unix = Some(commands::now_unix_secs());
        WatchdogAction::RebootModem
    }

    pub fn snapshot(&self) -> WatchdogState {
        let s = self.inner.lock().unwrap();
        WatchdogState {
            enabled: s.enabled,
            consecutive_failures: s.consecutive_failures,
            reboots_used: s.reboots_used,
            last_action: s.last_action.clone(),
            last_action_at_unix: s.last_action_at_unix,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_arm_and_confirm() {
        let guard = LockGuard::new();
        assert!(!guard.snapshot().active);

        guard.arm("5g", Duration::from_secs(60));
        let snap = guard.snapshot();
        assert!(snap.active);
        assert_eq!(snap.target_rat.as_deref(), Some("5g"));
        assert!(snap.remaining_secs.unwrap() <= 60);

        assert!(guard.confirm());
        assert!(!guard.snapshot().active);
        assert!(!guard.confirm());
    }

    #[test]
    fn test_expire_triggers_take() {
        let guard = LockGuard::new();
        guard.arm("4g", Duration::from_millis(20));
        assert_eq!(guard.take_if_expired(), None);

        thread::sleep(Duration::from_millis(30));
        assert_eq!(guard.take_if_expired().as_deref(), Some("4g"));
        assert!(!guard.snapshot().active);
    }

    #[test]
    fn test_watchdog_escalation_and_recovery() {
        let wd = NetworkWatchdog::new(true, 2, Duration::from_millis(30), 1);
        assert_eq!(wd.record_failure(true), WatchdogAction::None);
        assert_eq!(wd.record_failure(true), WatchdogAction::RestartInterfaces);
        assert_eq!(wd.record_failure(true), WatchdogAction::RebootModem);
        assert_eq!(wd.record_failure(true), WatchdogAction::Exhausted);

        wd.record_success();
        let snap = wd.snapshot();
        assert_eq!(snap.consecutive_failures, 0);
        assert_eq!(snap.reboots_used, 0);
        assert_eq!(snap.last_action.as_deref(), Some("recovered"));
    }

    #[test]
    fn test_watchdog_skips_ifup_when_no_sim() {
        let wd = NetworkWatchdog::new(true, 1, Duration::from_secs(60), 2);
        assert_eq!(wd.record_failure(false), WatchdogAction::RebootModem);
        assert_eq!(wd.record_failure(false), WatchdogAction::None); // cooldown active
    }
}
