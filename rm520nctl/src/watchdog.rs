use crate::state::LockGuardState;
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
}
