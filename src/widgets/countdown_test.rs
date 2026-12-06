use crate::{
    common::{AppTime, AppTimeFormat, Style},
    duration::{ONE_MINUTE, ONE_SECOND},
    events::TuiEventHandler,
    mono::{self, Mono},
    widgets::{
        countdown::{Countdown, CountdownState, CountdownStateArgs},
        test_utils::{DrawArgs, FIXED_TIME, Key, draw},
    },
};
use insta::assert_snapshot;
use ratatui::{Terminal, backend::TestBackend};
use std::time::Duration;

const INITIAL: Duration = ONE_MINUTE.saturating_mul(30);

fn app_tx() -> crate::events::AppEventTx {
    tokio::sync::mpsc::unbounded_channel().0
}

fn w() -> Countdown {
    Countdown {
        style: Style::default(),
        blink: false,
    }
}

fn args() -> CountdownStateArgs {
    CountdownStateArgs {
        initial_value: INITIAL,
        current_value: INITIAL,
        target_time: None,
        app_time: AppTime::Utc(FIXED_TIME),
        target_time_format: None,
        with_decis: false,
        app_tx: app_tx(),
        vim_motions: false,
    }
}

fn st_with_args(args: CountdownStateArgs) -> CountdownState {
    CountdownState::new(args)
}

fn st() -> CountdownState {
    st_with_args(args())
}

fn terminal(w: Countdown, st: CountdownState) -> Terminal<TestBackend> {
    draw(DrawArgs {
        widget: w,
        state: st,
        width: 70,
        height: 16,
    })
}

#[test]
fn test_countdown_initial() {
    let t = terminal(w(), st());
    assert_snapshot!("countdown_initial", t.backend());
}

#[test]
fn test_countdown_run() {
    let mut st = st_with_args(CountdownStateArgs {
        current_value: INITIAL - ONE_MINUTE,
        ..args()
    });
    st.update(Key::StartStop.into());
    let t = terminal(w(), st);
    assert_snapshot!("countdown_run", t.backend());
}

#[test]
fn test_countdown_pause() {
    let mut st = st_with_args(CountdownStateArgs {
        current_value: INITIAL - ONE_MINUTE.saturating_mul(5),
        ..args()
    });
    st.update(Key::StartStop.into());
    st.update(Key::StartStop.into());
    let t = terminal(w(), st);
    assert_snapshot!("countdown_pause", t.backend());
}

#[test]
fn test_countdown_done() {
    let st = st_with_args(CountdownStateArgs {
        current_value: Duration::ZERO,
        target_time: Some(FIXED_TIME.saturating_sub(time::Duration::seconds(2))),
        ..args()
    });
    let t = terminal(w(), st);
    assert_snapshot!("countdown_done", t.backend());
}

#[test]
fn test_countdown_edit_minutes() {
    let mut st = st();
    st.update(Key::Edit.into());
    let t = terminal(w(), st);
    assert_snapshot!("countdown_edit_minutes", t.backend());
}

#[test]
fn test_countdown_edit_seconds() {
    let mut st = st_with_args(CountdownStateArgs {
        current_value: ONE_SECOND.saturating_mul(12),
        ..args()
    });
    st.update(Key::Edit.into());
    let t = terminal(w(), st);
    assert_snapshot!("countdown_edit_seconds", t.backend());
}

#[test]
fn test_countdown_until_hhmmss() {
    let st = st_with_args(CountdownStateArgs {
        target_time_format: Some(AppTimeFormat::HhMmSs),
        ..args()
    });
    let t = terminal(w(), st);
    assert_snapshot!("countdown_until_hhmmss", t.backend());
}

#[test]
fn test_countdown_until_hhmm() {
    let st = st_with_args(CountdownStateArgs {
        target_time_format: Some(AppTimeFormat::HhMm),
        ..args()
    });
    let t = terminal(w(), st);
    assert_snapshot!("countdown_until_hhmm", t.backend());
}

#[test]
fn test_countdown_until_hh12mm() {
    let st = st_with_args(CountdownStateArgs {
        target_time_format: Some(AppTimeFormat::Hh12Mm),
        ..args()
    });
    let t = terminal(w(), st);
    assert_snapshot!("countdown_until_hh12mm", t.backend());
}

fn at(d: Duration) -> AppTime {
    AppTime::Utc(FIXED_TIME + d)
}

#[test]
fn test_no_wakeup_when_paused_and_static() {
    let mut st = st();
    let now = Mono::now();
    assert_eq!(st.next_change(now, true, 200), None);
    st.update(Key::StartStop.into());
    assert!(st.next_change(now, true, 200).is_some());
    st.update(Key::StartStop.into());
    assert_eq!(st.next_change(now, true, 200), None);
    // finish time moves with local time
    let mut st = st_with_args(CountdownStateArgs {
        target_time_format: Some(AppTimeFormat::HhMm),
        ..args()
    });
    st.sync(at(Duration::from_secs(10)));
    assert_eq!(
        st.next_change(now, true, 200),
        Some(now + Duration::from_secs(50) + crate::widgets::clock::STEP_DELAY)
    );
}

#[test]
fn test_done_late_keeps_finish_time() {
    let mut st = st_with_args(CountdownStateArgs {
        initial_value: ONE_SECOND,
        current_value: ONE_SECOND,
        ..args()
    });
    st.sync(at(Duration::ZERO));
    st.update(Key::StartStop.into());
    mono::advance(ONE_SECOND * 5);
    st.sync(at(ONE_SECOND * 5));
    assert!(st.get_clock().is_done());
    assert_eq!(st.get_target_time(), Some(FIXED_TIME + ONE_SECOND));
    assert_eq!(st.label(), "Countdown done +4");
}
