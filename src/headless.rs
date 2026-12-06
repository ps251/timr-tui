//! Countdown without TUI: waits for its deadline, runs `OnDone` once and exits.
//! It never touches the terminal (no raw mode, no stdin), so it can run in background.

use crate::{
    args::Args,
    common::{AppTime, AppTimeFormat, ClockName, ClockTypeId, Toggle},
    config::Settings,
    done::OnDone,
    duration::DurationEx,
    mono::{Alarm, Mono},
    storage::AppStorage,
};
use std::io::Write;
use std::time::Duration;
use time::OffsetDateTime;

/// Runs the countdown of `args` and returns the exit code
pub async fn run(args: &Args, stg: &AppStorage, settings: Settings) -> u8 {
    let duration = args.countdown.unwrap_or_default();
    let mut on_done = OnDone::new(args, stg, settings);
    // an explicit done command wins over the toggle stored by the TUI
    if args.done_command.is_some() {
        on_done.command_toggle = Toggle::On;
    }
    let mut signals = signals::Signals::listen();
    let deadline = Mono::now() + duration;
    print_start(duration);

    let alarm = Alarm::new();
    tokio::select! {
        () = alarm.wait_until(deadline) => {}
        signal = signals.recv() => return signal,
    }

    let type_id = ClockTypeId::Countdown;
    let name = ClockName::from(format!("{type_id:?}"));
    let mut tasks = on_done.run(type_id, name, None);
    let interrupted = tokio::select! {
        () = tasks.wait() => None,
        signal = signals.recv() => Some(signal),
    };
    match interrupted {
        Some(signal) => {
            tasks.stop().await;
            signal
        }
        None => 0,
    }
}

fn print_start(duration: Duration) {
    signals::ignore_background_output_stop();
    let now = AppTime::new();
    let done = OffsetDateTime::from(now) + duration;
    let done_time = match now {
        AppTime::Local(_) => AppTime::Local(done),
        AppTime::Utc(_) => AppTime::Utc(done),
    };
    let mut label = done_time.format(&AppTimeFormat::HhMmSs);
    if done.date() != OffsetDateTime::from(now).date() {
        label = format!("{} {label}", done_time.format_date());
    }
    if matches!(now, AppTime::Utc(_)) {
        label.push_str(" UTC");
    }
    // a closed stdout must not stop the countdown
    _ = writeln!(
        std::io::stdout(),
        "Countdown {}, done at {label}",
        DurationEx::from(duration)
    );
}

#[cfg(unix)]
mod signals {
    use futures::future::select_all;
    use tokio::signal::unix::{Signal, SignalKind, signal};

    /// Signals which end the countdown. A signal ignored at start (e.g. `SIGHUP` by
    /// `nohup` or `SIGINT` for `&` in scripts) stays ignored.
    pub struct Signals(Vec<(libc::c_int, Signal)>);

    impl Signals {
        pub fn listen() -> Self {
            Self(
                [libc::SIGINT, libc::SIGTERM, libc::SIGHUP]
                    .into_iter()
                    .filter(|&signo| !is_ignored(signo))
                    .filter_map(|signo| Some((signo, signal(SignalKind::from_raw(signo)).ok()?)))
                    .collect(),
            )
        }

        /// Waits for a signal and returns its exit code (128 + signal number)
        pub async fn recv(&mut self) -> u8 {
            if self.0.is_empty() {
                return std::future::pending().await;
            }
            let received = self.0.iter_mut().map(|(signo, signal)| {
                Box::pin(async move {
                    signal.recv().await;
                    *signo
                })
            });
            let (signo, ..) = select_all(received).await;
            u8::try_from(128 + signo).unwrap_or(u8::MAX)
        }
    }

    fn is_ignored(signo: libc::c_int) -> bool {
        let mut action = std::mem::MaybeUninit::<libc::sigaction>::zeroed();
        // SAFETY: a null new action only reads the current one into `action`
        unsafe {
            libc::sigaction(signo, std::ptr::null(), action.as_mut_ptr()) == 0
                && action.assume_init().sa_sigaction == libc::SIG_IGN
        }
    }

    /// Output of a background job must not stop it (`stty tostop`)
    pub fn ignore_background_output_stop() {
        // SAFETY: sets the disposition of `SIGTTOU` only
        unsafe { libc::signal(libc::SIGTTOU, libc::SIG_IGN) };
    }
}

#[cfg(not(unix))]
mod signals {
    pub struct Signals;

    impl Signals {
        pub fn listen() -> Self {
            Self
        }

        pub async fn recv(&mut self) -> u8 {
            match tokio::signal::ctrl_c().await {
                Ok(()) => 130,
                Err(_) => std::future::pending().await,
            }
        }
    }

    pub fn ignore_background_output_stop() {}
}
