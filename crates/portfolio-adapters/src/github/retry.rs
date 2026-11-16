//! Bounded retry for one metadata request: transient failures back off
//! exponentially, rate limits wait for Retry-After or the reset, and every wait
//! is cancellable. No jitter: one owner-run client, deterministic fixtures.
use portfolio_app::sync::Interruption;
use std::time::Duration;

/// GitHub asks clients to wait at least a minute when a secondary rate limit
/// gives neither Retry-After nor an exhausted primary limit.
const SECONDARY_LIMIT_WAIT: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: u8 = 10;
const MAX_TOTAL_WAIT: Duration = Duration::from_secs(3600);

/// Retry bounds that are out of range or inconsistent: a configuration
/// mistake, distinct from the source being unavailable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidRetryPolicy;
impl std::fmt::Display for InvalidRetryPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid retry policy bounds")
    }
}
impl std::error::Error for InvalidRetryPolicy {}

/// Validated retry bounds. Construct with [`RetryPolicy::new`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetryPolicy {
    max_attempts: u8,
    base_delay: Duration,
    max_delay: Duration,
    max_total_wait: Duration,
}
impl RetryPolicy {
    /// `max_attempts` counts every request, including the first (1..=10).
    /// A wait longer than `max_delay`, or one that would take the total over
    /// `max_total_wait` (at most one hour), is not taken: the request stops.
    pub fn new(
        max_attempts: u8,
        base_delay: Duration,
        max_delay: Duration,
        max_total_wait: Duration,
    ) -> Result<Self, InvalidRetryPolicy> {
        if !(1..=MAX_ATTEMPTS).contains(&max_attempts)
            || base_delay > max_delay
            || max_delay > max_total_wait
            || max_total_wait > MAX_TOTAL_WAIT
        {
            return Err(InvalidRetryPolicy);
        }
        Ok(Self {
            max_attempts,
            base_delay,
            max_delay,
            max_total_wait,
        })
    }
    pub fn max_attempts(&self) -> u8 {
        self.max_attempts
    }
    pub(super) fn backoff(&self, attempt: u8) -> Duration {
        let factor = 1u32 << (attempt - 1).min(16);
        self.base_delay.saturating_mul(factor).min(self.max_delay)
    }
}

/// Trusted waiting and cancellation, supplied by the composition root.
pub trait GitHubPacer {
    /// Current Unix time in seconds, used only for `x-ratelimit-reset`.
    fn epoch_seconds(&self) -> u64;
    /// Whether the caller has cancelled. Checked before every request.
    fn cancelled(&self) -> bool;
    /// Wait for `delay`; `false` means cancellation interrupted the wait.
    fn wait(&self, delay: Duration) -> bool;
}

/// Raw rate-limit header values as received; parsed strictly here.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RateHeaders {
    pub retry_after: Option<String>,
    /// `x-ratelimit-remaining`.
    pub remaining: Option<String>,
    /// `x-ratelimit-reset`, Unix seconds.
    pub reset: Option<String>,
}

/// What the retry loop does after one response.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Next {
    /// Hand the response to the caller.
    Done,
    /// Wait `delay`, then retry; if retrying is not allowed, stop with `reason`.
    Retry {
        delay: Duration,
        reason: Interruption,
    },
}

/// Delta-seconds only; GitHub never sends the HTTP-date form.
fn seconds(value: &str) -> Result<u64, Interruption> {
    if value.is_empty() || value.len() > 12 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Interruption::RateLimited);
    }
    value.parse().map_err(|_| Interruption::RateLimited)
}

/// Classify a status. Malformed rate headers stop as rate limited rather than
/// guess a wait.
pub(super) fn classify(
    status: u16,
    rate: &RateHeaders,
    now: u64,
    policy: &RetryPolicy,
    attempt: u8,
) -> Result<Next, Interruption> {
    if matches!(status, 500 | 502 | 503 | 504) {
        return Ok(Next::Retry {
            delay: policy.backoff(attempt),
            reason: Interruption::Unavailable,
        });
    }
    if !matches!(status, 403 | 429) {
        return Ok(Next::Done);
    }
    let retry_after = rate.retry_after.as_deref().map(seconds).transpose()?;
    let remaining = rate.remaining.as_deref().map(seconds).transpose()?;
    let reset = rate.reset.as_deref().map(seconds).transpose()?;
    let exhausted = remaining == Some(0);
    // A 403 without rate-limit evidence is an access decision, not a limit.
    if status == 403 && retry_after.is_none() && !exhausted {
        return Ok(Next::Done);
    }
    let delay = match (retry_after, exhausted, reset) {
        (Some(after), _, _) => Duration::from_secs(after),
        // Floored at base_delay: a stale or skewed reset must not burn the
        // remaining attempts back to back.
        (None, true, Some(reset)) => {
            Duration::from_secs(reset.saturating_sub(now)).max(policy.base_delay)
        }
        _ => SECONDARY_LIMIT_WAIT,
    };
    Ok(Next::Retry {
        delay,
        reason: Interruption::RateLimited,
    })
}

/// Whether another attempt may wait `delay` after `waited` so far.
pub(super) fn may_wait(
    policy: &RetryPolicy,
    attempt: u8,
    waited: Duration,
    delay: Duration,
) -> bool {
    attempt < policy.max_attempts
        && delay <= policy.max_delay
        && waited.saturating_add(delay) <= policy.max_total_wait
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> RetryPolicy {
        RetryPolicy::new(
            4,
            Duration::from_secs(1),
            Duration::from_secs(60),
            Duration::from_secs(120),
        )
        .unwrap()
    }
    fn rate(after: Option<&str>, remaining: Option<&str>, reset: Option<&str>) -> RateHeaders {
        RateHeaders {
            retry_after: after.map(str::to_owned),
            remaining: remaining.map(str::to_owned),
            reset: reset.map(str::to_owned),
        }
    }
    fn retry(delay: u64, reason: Interruption) -> Next {
        Next::Retry {
            delay: Duration::from_secs(delay),
            reason,
        }
    }

    #[test]
    fn policy_bounds_are_validated() {
        let s = Duration::from_secs;
        assert!(RetryPolicy::new(0, s(1), s(1), s(1)).is_err());
        assert!(RetryPolicy::new(11, s(1), s(1), s(1)).is_err());
        assert!(RetryPolicy::new(3, s(2), s(1), s(1)).is_err());
        assert!(RetryPolicy::new(3, s(1), s(2), s(1)).is_err());
        assert!(RetryPolicy::new(3, s(1), s(1), s(3601)).is_err());
        assert!(RetryPolicy::new(1, s(0), s(0), s(0)).is_ok());
        assert!(RetryPolicy::new(10, s(1), s(60), s(3600)).is_ok());
    }

    #[test]
    fn invalid_bounds_are_a_config_error_not_unavailability() {
        let s = Duration::from_secs;
        assert_eq!(
            RetryPolicy::new(0, s(1), s(1), s(1)),
            Err(InvalidRetryPolicy)
        );
        assert_eq!(
            RetryPolicy::new(3, s(1), s(1), s(3601)),
            Err(InvalidRetryPolicy)
        );
        assert_eq!(
            InvalidRetryPolicy.to_string(),
            "invalid retry policy bounds"
        );
    }

    #[test]
    fn server_errors_back_off_exponentially_up_to_the_cap() {
        let p = policy();
        let none = RateHeaders::default();
        assert_eq!(
            classify(503, &none, 0, &p, 1),
            Ok(retry(1, Interruption::Unavailable))
        );
        assert_eq!(
            classify(500, &none, 0, &p, 3),
            Ok(retry(4, Interruption::Unavailable))
        );
        assert_eq!(
            classify(502, &none, 0, &p, 10),
            Ok(retry(60, Interruption::Unavailable))
        );
        for status in [200, 304, 401, 404, 501] {
            assert_eq!(classify(status, &none, 0, &p, 1), Ok(Next::Done));
        }
    }

    #[test]
    fn rate_limits_respect_retry_after_then_reset_then_one_minute() {
        let p = policy();
        let limited = Interruption::RateLimited;
        let headers = rate(Some("7"), Some("0"), Some("1000"));
        assert_eq!(classify(429, &headers, 900, &p, 1), Ok(retry(7, limited)));
        let headers = rate(None, Some("0"), Some("1030"));
        assert_eq!(classify(403, &headers, 1000, &p, 1), Ok(retry(30, limited)));
        // A reset at or before now waits base_delay (1s), not zero.
        assert_eq!(classify(403, &headers, 2000, &p, 1), Ok(retry(1, limited)));
        assert_eq!(classify(403, &headers, 1030, &p, 1), Ok(retry(1, limited)));
        let none = RateHeaders::default();
        assert_eq!(classify(429, &none, 0, &p, 1), Ok(retry(60, limited)));
    }

    #[test]
    fn plain_403_is_an_access_decision() {
        let headers = rate(None, Some("4999"), Some("1030"));
        assert_eq!(classify(403, &headers, 0, &policy(), 1), Ok(Next::Done));
    }

    #[test]
    fn malformed_rate_headers_stop_without_waiting() {
        for headers in [
            rate(Some("Wed, 21 Oct 2026 07:28:00 GMT"), None, None),
            rate(Some("-1"), None, None),
            rate(None, Some(""), None),
            rate(None, Some("0"), Some("9999999999999")),
        ] {
            assert_eq!(
                classify(429, &headers, 0, &policy(), 1),
                Err(Interruption::RateLimited)
            );
        }
    }

    #[test]
    fn waits_are_bounded_by_attempts_delay_and_budget() {
        let p = policy();
        let s = Duration::from_secs;
        assert!(may_wait(&p, 1, s(0), s(60)));
        assert!(!may_wait(&p, 4, s(0), s(1)));
        assert!(!may_wait(&p, 1, s(0), s(61)));
        assert!(!may_wait(&p, 2, s(100), s(21)));
    }
}
