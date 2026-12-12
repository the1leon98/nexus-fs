//! Path locks for changing operations (ARCHITECTURE.md 5, SECURITY.md 6).
//!
//! An operation locks every path it touches, including the parent folders of a move, before it
//! changes anything. Locks are taken in the same order for every operation: the sorted keys. That
//! order removes the classic deadlock of two moves that swap their targets.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use tokio::time::{Instant, timeout_at};

/// How long an operation waits for a path before it reports `BUSY`.
pub const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a path could not be locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LockError {
    /// Another operation held the path for longer than the timeout.
    #[error("another operation is using this path")]
    Busy,
}

/// Pointers to locks, one per path key.
#[derive(Debug, Default)]
pub struct PathLocks {
    inner: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl PathLocks {
    /// Creates an empty set of locks.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Locks every key and returns the guards in the order the caller passed.
    ///
    /// The keys are sorted internally, so two operations that touch the same paths always take
    /// their locks in the same global order. Duplicate keys are locked once. If the timeout
    /// expires, everything acquired so far is released by dropping the guards.
    ///
    /// # Errors
    /// Returns [`LockError::Busy`] when a key stays locked for longer than `timeout`.
    pub async fn acquire(
        &self,
        keys: &[String],
        timeout: Duration,
    ) -> Result<Vec<OwnedMutexGuard<()>>, LockError> {
        let mut unique: Vec<&str> = keys.iter().map(String::as_str).collect();
        unique.sort_unstable();
        unique.dedup();

        let deadline = Instant::now() + timeout;
        let mut guards = Vec::with_capacity(unique.len());
        for key in unique {
            let lock = self.lock_for(key);
            match timeout_at(deadline, lock.lock_owned()).await {
                Ok(guard) => guards.push(guard),
                Err(_) => return Err(LockError::Busy),
            }
        }
        Ok(guards)
    }

    fn lock_for(&self, key: &str) -> Arc<AsyncMutex<()>> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A key that no operation holds or waits for can go; the map must not grow with every
        // path the user ever touches.
        inner.retain(|_, lock| Arc::strong_count(lock) > 1);
        Arc::clone(inner.entry(key.to_owned()).or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn keys(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[tokio::test]
    async fn a_held_path_times_out_with_busy() {
        let locks = PathLocks::new();
        let first = locks
            .acquire(&keys(&[r"c:\a"]), Duration::from_secs(1))
            .await
            .unwrap();
        let second = locks
            .acquire(&keys(&[r"c:\a"]), Duration::from_millis(20))
            .await;
        assert_eq!(second.unwrap_err(), LockError::Busy);
        drop(first);
        assert!(
            locks
                .acquire(&keys(&[r"c:\a"]), Duration::from_secs(1))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn different_paths_can_be_held_at_the_same_time() {
        let locks = PathLocks::new();
        let _first = locks
            .acquire(&keys(&[r"c:\a"]), Duration::from_secs(1))
            .await
            .unwrap();
        assert!(
            locks
                .acquire(&keys(&[r"c:\b"]), Duration::from_millis(100))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn opposite_lock_sets_do_not_deadlock() {
        let locks = std::sync::Arc::new(PathLocks::new());
        let a = locks.clone();
        let b = locks.clone();
        let first = tokio::spawn(async move {
            a.acquire(&keys(&[r"c:\a", r"c:\b"]), Duration::from_secs(2))
                .await
                .map(drop)
        });
        let second = tokio::spawn(async move {
            b.acquire(&keys(&[r"c:\b", r"c:\a"]), Duration::from_secs(2))
                .await
                .map(drop)
        });
        let (first, second) = tokio::join!(first, second);
        assert!(first.unwrap().is_ok());
        let second = second.unwrap();
        assert!(second.is_ok(), "{second:?}");
    }

    #[tokio::test]
    async fn duplicate_keys_are_locked_once() {
        let locks = PathLocks::new();
        let guards = locks
            .acquire(&keys(&[r"c:\a", r"c:\a"]), Duration::from_millis(100))
            .await
            .unwrap();
        assert_eq!(guards.len(), 1);
    }
}
