//! Monotonic time which keeps counting while the system is suspended.
//!
//! Linux: `CLOCK_BOOTTIME` and wakeups by a `timerfd` on the same clock,
//! so a deadline passed during suspend fires right after resume.
//! Other platforms: `std::time::Instant` and `tokio::time::sleep`.

use std::ops::Add;
use std::time::Duration;

#[cfg(test)]
pub use clock::advance;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mono(Duration);

impl Mono {
    pub fn now() -> Self {
        Self(clock::now())
    }

    /// Time elapsed since `earlier` (zero if `earlier` is later)
    pub fn since(self, earlier: Mono) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    pub fn saturating_sub(self, d: Duration) -> Self {
        Self(self.0.saturating_sub(d))
    }
}

impl Add<Duration> for Mono {
    type Output = Mono;

    fn add(self, d: Duration) -> Mono {
        Self(self.0.saturating_add(d))
    }
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "android")))]
mod clock {
    use rustix::time::{ClockId, clock_gettime};
    use std::time::Duration;

    pub fn now() -> Duration {
        let ts = clock_gettime(ClockId::Boottime);
        Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
    }
}

#[cfg(all(not(test), not(any(target_os = "linux", target_os = "android"))))]
mod clock {
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    pub fn now() -> Duration {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }
}

/// One-shot wakeup at a `Mono` point in time
pub struct Alarm {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    timer: Option<tokio::io::unix::AsyncFd<std::os::fd::OwnedFd>>,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
impl Alarm {
    pub fn new() -> Self {
        use rustix::time::{TimerfdClockId, TimerfdFlags, timerfd_create};
        let timer = timerfd_create(
            TimerfdClockId::Boottime,
            TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC,
        )
        .map_err(std::io::Error::from)
        .and_then(tokio::io::unix::AsyncFd::new)
        .inspect_err(|err| tracing::error!("timerfd: {err}, falling back to tokio timer"))
        .ok();
        Self { timer }
    }

    pub async fn wait_until(&self, at: Mono) {
        if let Some(timer) = &self.timer {
            match Self::wait_timerfd(timer, at).await {
                Ok(()) => return,
                Err(err) => tracing::error!("timerfd: {err}"),
            }
        }
        sleep_until(at).await
    }

    async fn wait_timerfd(
        timer: &tokio::io::unix::AsyncFd<std::os::fd::OwnedFd>,
        at: Mono,
    ) -> std::io::Result<()> {
        use rustix::time::{Itimerspec, TimerfdTimerFlags, Timespec, timerfd_settime};
        let value = Itimerspec {
            it_interval: Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
            // zero would disarm the timer
            it_value: Timespec {
                tv_sec: at.0.as_secs() as _,
                tv_nsec: at.0.subsec_nanos().max(1) as _,
            },
        };
        timerfd_settime(timer.get_ref(), TimerfdTimerFlags::ABSTIME, &value)?;
        loop {
            let mut guard = timer.readable().await?;
            let mut expirations = [0u8; 8];
            match guard.try_io(|fd| Ok(rustix::io::read(fd.get_ref(), &mut expirations)?)) {
                Ok(result) => return result.map(|_| ()),
                // stale readiness of an earlier, re-armed timer
                Err(_would_block) => continue,
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
impl Alarm {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn wait_until(&self, at: Mono) {
        sleep_until(at).await
    }
}

async fn sleep_until(at: Mono) {
    let remaining = at.since(Mono::now());
    if !remaining.is_zero() {
        tokio::time::sleep(remaining).await;
    }
}

#[cfg(test)]
mod clock {
    use std::cell::Cell;
    use std::time::Duration;

    thread_local! {
        static NOW: Cell<Duration> = const { Cell::new(Duration::from_secs(1_000)) };
    }

    pub fn now() -> Duration {
        NOW.get()
    }

    /// Moves the (thread local) test clock forward
    pub fn advance(d: Duration) {
        NOW.set(NOW.get() + d);
    }
}
