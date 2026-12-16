//! In-memory sliding-window rate limiter per agent profile (SECURITY.md 3, S6-08).
//!
//! Humans are never limited. Every accepted agent request is recorded in a one-minute window;
//! requests above `agent_profiles.rate_limit_per_min` get `RATE_LIMITED` with `retry_after_ms`.
//! The first over-limit request of a minute is reported once for the audit log; the rest of the
//! burst is rejected without another audit entry.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Length of the sliding rate-limit window in milliseconds.
pub(crate) const WINDOW_MS: i64 = 60_000;

/// Result of one rate-limit check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RateDecision {
    /// The request is within the limit and was counted.
    Allowed,
    /// The request is above the limit.
    Limited {
        /// Milliseconds until the oldest counted request leaves the window.
        retry_after_ms: u64,
        /// Whether this is the first over-limit request of the current minute.
        first_in_audit_window: bool,
    },
}

#[derive(Debug, Default)]
struct Bucket {
    hits: VecDeque<i64>,
    last_audit_ms: Option<i64>,
}

/// Sliding-window limiter keyed by profile identifier.
#[derive(Debug, Default)]
pub(crate) struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl RateLimiter {
    /// Checks one request at time `now_ms` and counts it when allowed.
    pub(crate) fn check(&self, profile_id: &str, limit_per_min: u32, now_ms: i64) -> RateDecision {
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bucket = buckets.entry(profile_id.to_owned()).or_default();
        while let Some(front) = bucket.hits.front() {
            if now_ms.saturating_sub(*front) >= WINDOW_MS {
                bucket.hits.pop_front();
            } else {
                break;
            }
        }
        let limit = usize::try_from(limit_per_min.max(1)).unwrap_or(usize::MAX);
        if bucket.hits.len() < limit {
            bucket.hits.push_back(now_ms);
            return RateDecision::Allowed;
        }
        let oldest = bucket.hits.front().copied().unwrap_or(now_ms);
        let retry_after_ms = u64::try_from(
            oldest
                .saturating_add(WINDOW_MS)
                .saturating_sub(now_ms)
                .max(1),
        )
        .unwrap_or(1);
        let first_in_audit_window = match bucket.last_audit_ms {
            Some(last) if now_ms.saturating_sub(last) < WINDOW_MS => false,
            _ => {
                bucket.last_audit_ms = Some(now_ms);
                true
            }
        };
        RateDecision::Limited {
            retry_after_ms,
            first_in_audit_window,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_after_the_configured_number_and_recovers_after_one_minute() {
        let limiter = RateLimiter::default();
        for second in 0..120 {
            assert_eq!(
                limiter.check("writer", 120, i64::from(second) * 500),
                RateDecision::Allowed
            );
        }
        let limited = limiter.check("writer", 120, 59_999);
        assert_eq!(
            limited,
            RateDecision::Limited {
                retry_after_ms: 1,
                first_in_audit_window: true,
            }
        );
        assert_eq!(
            limiter.check("writer", 120, 59_999),
            RateDecision::Limited {
                retry_after_ms: 1,
                first_in_audit_window: false,
            }
        );
        assert_eq!(limiter.check("writer", 120, 120_000), RateDecision::Allowed);
    }
}
