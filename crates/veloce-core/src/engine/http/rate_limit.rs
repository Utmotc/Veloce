use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Smooth asynchronous debt-based token-bucket rate limiter supporting live dynamic limit updates.
/// A `limit_bps` of 0 means unlimited.
pub struct RateLimiter {
    limit_bps: AtomicU64,
    state: Mutex<BucketState>,
}

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

fn burst_for(limit_bps: u64) -> f64 {
    if limit_bps == 0 {
        return 0.0;
    }
    let lim = limit_bps as f64;
    if lim < 16_384.0 {
        lim.max(1.0)
    } else {
        (lim * 0.25).clamp(16_384.0, lim)
    }
}

impl RateLimiter {
    pub fn new(limit_bps: u64) -> Self {
        Self {
            limit_bps: AtomicU64::new(limit_bps),
            state: Mutex::new(BucketState {
                tokens: burst_for(limit_bps),
                last_refill: Instant::now(),
            }),
        }
    }

    pub fn set_limit(&self, limit_bps: u64) {
        self.limit_bps.store(limit_bps, Ordering::Relaxed);
        if let Ok(mut state) = self.state.try_lock() {
            state.last_refill = Instant::now();
            if limit_bps == 0 {
                state.tokens = 0.0;
            } else {
                let min_debt = -(limit_bps as f64 * 0.5);
                let max_burst = burst_for(limit_bps);
                state.tokens = state.tokens.clamp(min_debt, max_burst);
            }
        }
    }

    pub fn limit(&self) -> u64 {
        self.limit_bps.load(Ordering::Relaxed)
    }

    /// Acquire permission to consume `bytes` bytes, sleeping smoothly when the bucket enters debt.
    /// Returns `false` if cancelled while waiting.
    pub async fn acquire(&self, bytes: u64, cancel: &CancellationToken) -> bool {
        if bytes == 0 {
            return true;
        }
        let initial_limit = self.limit_bps.load(Ordering::Relaxed);
        if initial_limit == 0 {
            return true;
        }

        let mut debt_bytes = {
            let mut state = self.state.lock().await;
            let limit = self.limit_bps.load(Ordering::Relaxed);
            if limit == 0 {
                return true;
            }
            let now = Instant::now();
            let elapsed = now.duration_since(state.last_refill).as_secs_f64();
            state.last_refill = now;

            let burst = burst_for(limit);
            state.tokens = (state.tokens + elapsed * (limit as f64)).min(burst);
            state.tokens -= bytes as f64;
            if state.tokens >= 0.0 {
                return true;
            }
            -state.tokens
        };

        // Pay down assigned debt outside the mutex in <= 50ms slices so live updates and cancels stay responsive.
        while debt_bytes > 0.0 {
            let cur_limit = self.limit_bps.load(Ordering::Relaxed);
            if cur_limit == 0 {
                return true;
            }
            let wait_secs = (debt_bytes / (cur_limit as f64)).clamp(0.002, 0.05);
            let before = Instant::now();
            tokio::select! {
                _ = cancel.cancelled() => return false,
                _ = tokio::time::sleep(Duration::from_secs_f64(wait_secs)) => {}
            }
            let elapsed = before.elapsed().as_secs_f64();
            debt_bytes -= elapsed * (cur_limit as f64);
        }

        true
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn low_rate_large_chunks_do_not_livelock() {
        let limiter = RateLimiter::new(32_768);
        let cancel = CancellationToken::new();
        let start = Instant::now();

        for _ in 0..3 {
            let ok = tokio::time::timeout(
                Duration::from_secs(4),
                limiter.acquire(32_768, &cancel),
            )
            .await
            .expect("rate limiter must not livelock");
            assert!(ok);
        }

        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(1_400),
            "expected rate limiting delay, got {elapsed:?}"
        );
        assert!(
            elapsed <= Duration::from_millis(4_500),
            "expected reasonable completion time, got {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn dynamic_zero_limit_unblocks_waiting_acquire() {
        let limiter = Arc::new(RateLimiter::new(8_192));
        let cancel = CancellationToken::new();
        // Drain initial burst
        assert!(limiter.acquire(8_192, &cancel).await);

        let lim_c = Arc::clone(&limiter);
        let cancel_c = cancel.clone();
        let handle = tokio::spawn(async move { lim_c.acquire(81_920, &cancel_c).await });

        tokio::time::sleep(Duration::from_millis(60)).await;
        limiter.set_limit(0);

        let res = tokio::time::timeout(Duration::from_millis(300), handle)
            .await
            .expect("switching limit to 0 must unblock promptly")
            .expect("join ok");
        assert!(res);
    }

    use std::sync::Arc;
}
