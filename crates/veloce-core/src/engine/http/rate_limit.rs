use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Smooth asynchronous token-bucket rate limiter supporting live dynamic limit updates.
/// A `limit_bps` of 0 means unlimited.
pub struct RateLimiter {
    limit_bps: AtomicU64,
    state: Mutex<BucketState>,
}

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

impl RateLimiter {
    pub fn new(limit_bps: u64) -> Self {
        Self {
            limit_bps: AtomicU64::new(limit_bps),
            state: Mutex::new(BucketState {
                tokens: limit_bps as f64,
                last_refill: Instant::now(),
            }),
        }
    }

    pub fn set_limit(&self, limit_bps: u64) {
        self.limit_bps.store(limit_bps, Ordering::Relaxed);
    }

    pub fn limit(&self) -> u64 {
        self.limit_bps.load(Ordering::Relaxed)
    }

    /// Acquire permission to consume `bytes` bytes, sleeping smoothly if over budget.
    /// Returns `false` if cancelled while waiting.
    pub async fn acquire(&self, bytes: u64, cancel: &CancellationToken) -> bool {
        if bytes == 0 {
            return true;
        }
        loop {
            let limit = self.limit_bps.load(Ordering::Relaxed);
            if limit == 0 {
                return true;
            }

            let wait_duration = {
                let mut state = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(state.last_refill).as_secs_f64();
                state.last_refill = now;

                // Refill up to 1 second of burst capacity (minimum 64 KiB for smooth reads)
                let burst = (limit as f64).max(65536.0);
                state.tokens = (state.tokens + elapsed * (limit as f64)).min(burst);

                let needed = bytes as f64;
                if state.tokens >= needed {
                    state.tokens -= needed;
                    None
                } else {
                    let deficit = needed - state.tokens;
                    state.tokens = 0.0;
                    let secs = (deficit / (limit as f64)).clamp(0.005, 0.5);
                    Some(Duration::from_secs_f64(secs))
                }
            };

            match wait_duration {
                None => return true,
                Some(dur) => {
                    tokio::select! {
                        _ = cancel.cancelled() => return false,
                        _ = tokio::time::sleep(dur) => {}
                    }
                }
            }
        }
    }
}
