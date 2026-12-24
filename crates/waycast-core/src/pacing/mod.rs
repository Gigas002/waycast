//! When frames go out. Times are passed in, never read from a clock here.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// A constant rate: frame `k` is due `k / fps` seconds after the start, whether or not the
/// screen changed (raw frames carry no timestamps, so their count is the time).
#[derive(Debug, Clone)]
pub struct Pacer {
    fps: NonZeroU32,
    start: Instant,
    sent: u64,
}

impl Pacer {
    /// Frame 0 is due at `start`.
    pub fn new(fps: NonZeroU32, start: Instant) -> Self {
        Self {
            fps,
            start,
            sent: 0,
        }
    }

    /// When frame `k` is due. Computed from the start, so rounding never drifts.
    fn at(&self, k: u64) -> Instant {
        let nanos = u128::from(k) * 1_000_000_000 / u128::from(self.fps.get());
        self.start + Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    /// How many frames are due by `now` and not yet counted; they count as sent. More than
    /// one when the caller fell behind: the last frame goes out that many times.
    pub fn due(&mut self, now: Instant) -> u64 {
        let mut n = 0;
        while self.at(self.sent) <= now {
            self.sent += 1;
            n += 1;
        }
        n
    }

    /// When the next frame is due.
    pub fn next(&self) -> Instant {
        self.at(self.sent)
    }
}

/// At most `fps` frames a second, each only when there is one: frames closer than
/// `1 / fps` to the last one let through are held back.
#[derive(Debug, Clone)]
pub struct RateLimit {
    interval: Duration,
    last: Option<Instant>,
}

impl RateLimit {
    /// Lets through at most `fps` frames a second.
    pub fn new(fps: NonZeroU32) -> Self {
        Self {
            interval: Duration::from_secs(1) / fps.get(),
            last: None,
        }
    }

    /// Lets through at most `fps` frames a second from now on, counting from the last one.
    pub fn set_fps(&mut self, fps: NonZeroU32) {
        self.interval = Duration::from_secs(1) / fps.get();
    }

    /// Whether a frame may go out at `now`; if so it counts as the last one.
    pub fn allow(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < self.interval)
        {
            return false;
        }
        self.last = Some(now);
        true
    }

    /// When the next frame may go out.
    pub fn next(&self) -> Option<Instant> {
        self.last.map(|last| last + self.interval)
    }
}
