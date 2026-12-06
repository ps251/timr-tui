use std::marker::PhantomData;
use std::time::Duration;
use std::{fmt, ops::Mul};
use strum::Display;

use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Span,
    widgets::{StatefulWidget, Widget},
};

use crate::widgets::clock_elements::FOUR_DIGITS_WIDTH;
use crate::widgets::progressbar;
use crate::{
    common::{ClockDescription, ClockName, ClockTypeId, Style as DigitStyle},
    duration::{
        ClockDuration, DurationEx, MAX_DURATION, ONE_DAY, ONE_DECI_SECOND, ONE_HOUR, ONE_MINUTE,
        ONE_SECOND, ONE_YEAR,
    },
    events::{AppEvent, AppEventTx},
    mono::Mono,
    widgets::clock_elements::{
        COLON_WIDTH, Colon, DIGIT_HEIGHT, DIGIT_LABEL_WIDTH, DIGIT_SPACE_WIDTH, DIGIT_WIDTH,
        DOT_WIDTH, Digit, Dot, THREE_DIGITS_WIDTH, TWO_DIGITS_WIDTH,
    },
};

#[derive(Debug, Copy, Clone, Display, PartialEq, Eq)]
pub enum Time {
    Decis,
    Seconds,
    Minutes,
    Hours,
    Days,
    Years,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Initial,
    Tick,
    Pause,
    Editable(
        Time,
        Box<Mode>, /* previous mode before starting editing */
    ),
    Done,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mode::Initial => write!(f, "[]"),
            Mode::Tick => write!(f, ">"),
            Mode::Pause => write!(f, "||"),
            Mode::Editable(time, _) => match time {
                Time::Decis => write!(f, "[edit deciseconds]"),
                Time::Seconds => write!(f, "[edit seconds]"),
                Time::Minutes => write!(f, "[edit minutes]"),
                Time::Hours => write!(f, "[edit hours]"),
                Time::Days => write!(f, "[edit days]"),
                Time::Years => write!(f, "[edit years]"),
            },
            Mode::Done => write!(f, "done"),
        }
    }
}

// Clock format:
// From `1s` up to `999y 364d 23:59:59`
#[derive(Debug, Copy, Clone, PartialEq, Eq, Display, PartialOrd, Ord)]
pub enum Format {
    S,
    Ss,
    MSs,
    MmSs,
    HMmSs,
    HhMmSs,
    DHhMmSs,
    DdHhMmSs,
    DddHhMmSs,
    YDHhMmSs,
    YDdHhMmSs,
    YDddHhMmSs,
    YyDHhMmSs,
    YyDdHhMmSs,
    YyDddHhMmSs,
    YyyDHhMmSs,
    YyyDdHhMmSs,
    YyyDddHhMmSs,
    YyyyDHhMmSs,
    YyyyDdHhMmSs,
    YyyyDddHhMmSs,
}

pub fn format_by_duration<D: ClockDuration>(d: &D) -> Format {
    if d.years() >= 1000 && d.days_mod() >= 100 {
        Format::YyyyDddHhMmSs
    } else if d.years() >= 1000 && d.days_mod() >= 10 {
        Format::YyyyDdHhMmSs
    } else if d.years() >= 1000 && d.days() >= 1 {
        Format::YyyyDHhMmSs
    } else if d.years() >= 100 && d.days_mod() >= 100 {
        Format::YyyDddHhMmSs
    } else if d.years() >= 100 && d.days_mod() >= 10 {
        Format::YyyDdHhMmSs
    } else if d.years() >= 100 && d.days() >= 1 {
        Format::YyyDHhMmSs
    } else if d.years() >= 10 && d.days_mod() >= 100 {
        Format::YyDddHhMmSs
    } else if d.years() >= 10 && d.days_mod() >= 10 {
        Format::YyDdHhMmSs
    } else if d.years() >= 10 && d.days() >= 1 {
        Format::YyDHhMmSs
    } else if d.years() >= 1 && d.days_mod() >= 100 {
        Format::YDddHhMmSs
    } else if d.years() >= 1 && d.days_mod() >= 10 {
        Format::YDdHhMmSs
    } else if d.years() >= 1 && d.days() >= 1 {
        Format::YDHhMmSs
    } else if d.days() >= 100 {
        Format::DddHhMmSs
    } else if d.days() >= 10 {
        Format::DdHhMmSs
    } else if d.days() >= 1 {
        Format::DHhMmSs
    } else if d.hours() >= 10 {
        Format::HhMmSs
    } else if d.hours() >= 1 {
        Format::HMmSs
    } else if d.minutes() >= 10 {
        Format::MmSs
    } else if d.minutes() >= 1 {
        Format::MSs
    } else if d.seconds() >= 10 {
        Format::Ss
    } else {
        Format::S
    }
}

pub fn time_by_format(format: &Format) -> Time {
    match format {
        Format::YDddHhMmSs
        | Format::YDdHhMmSs
        | Format::YDHhMmSs
        | Format::YyDddHhMmSs
        | Format::YyDdHhMmSs
        | Format::YyDHhMmSs
        | Format::YyyDddHhMmSs
        | Format::YyyDdHhMmSs
        | Format::YyyDHhMmSs
        | Format::YyyyDddHhMmSs
        | Format::YyyyDdHhMmSs
        | Format::YyyyDHhMmSs => Time::Years,
        Format::DddHhMmSs | Format::DdHhMmSs | Format::DHhMmSs => Time::Days,
        Format::HhMmSs | Format::HMmSs => Time::Hours,
        Format::MmSs | Format::MSs => Time::Minutes,
        Format::Ss | Format::S => Time::Seconds,
    }
}

pub fn count_by_mode(times: u32, mode: &Mode) -> Duration {
    match mode {
        Mode::Editable(Time::Decis, _) => ONE_DECI_SECOND.mul(times),
        Mode::Editable(Time::Seconds, _) => ONE_SECOND.mul(times),
        Mode::Editable(Time::Minutes, _) => ONE_MINUTE.mul(times),
        Mode::Editable(Time::Hours, _) => ONE_HOUR.mul(times),
        Mode::Editable(Time::Days, _) => ONE_DAY.mul(times),
        Mode::Editable(Time::Years, _) => ONE_YEAR.mul(times),
        _ => Duration::ZERO,
    }
}

const RANGE_OF_DONE_COUNT: u64 = 4;
pub const MAX_DONE_COUNT: u64 = RANGE_OF_DONE_COUNT * 5;
/// Duration of one `done_count` step
const DONE_COUNT_STEP: Duration = ONE_DECI_SECOND;
/// Wakeup delay after a falling value has crossed a boundary,
/// to make sure the shown (truncated) value has changed
pub const STEP_DELAY: Duration = Duration::from_millis(1);

/// Counting direction of a running clock
pub trait ClockKind {
    /// Value after running `elapsed` time starting at `value`
    fn advance(value: DurationEx, elapsed: Duration) -> DurationEx;

    fn is_finished(value: &DurationEx) -> bool;

    /// Running time from `value` until the clock finishes
    fn until_finished(value: Duration) -> Duration;

    /// Running time from `value` until its multiple of `unit` changes (or the clock finishes)
    fn until_step(value: Duration, unit: Duration) -> Duration;
}

fn rem(value: Duration, unit: Duration) -> Duration {
    Duration::from_nanos((value.as_nanos() % unit.as_nanos()) as u64)
}

/// Counter (in `DONE_COUNT_STEP`s) running down after a clock is done, used for blinking.
#[derive(Debug, Clone, Copy, Default)]
pub struct DoneCount {
    done_at: Option<Mono>,
    /// `None` before and after counting
    count: Option<u64>,
}

impl DoneCount {
    pub fn start(&mut self, done_at: Mono) {
        self.done_at = Some(done_at);
        self.sync();
    }

    pub fn sync(&mut self) {
        let now = Mono::now();
        self.count = self.done_at.and_then(|done_at| {
            let steps = now.since(done_at).as_nanos() / DONE_COUNT_STEP.as_nanos();
            MAX_DONE_COUNT.checked_sub(steps.try_into().unwrap_or(u64::MAX))
        });
    }

    pub fn get(&self) -> Option<u64> {
        self.count
    }

    pub fn done_at(&self) -> Option<Mono> {
        self.done_at
    }

    /// Time counting ends
    pub fn end(&self) -> Option<Mono> {
        self.count?;
        self.done_at
            .map(|done_at| done_at + DONE_COUNT_STEP * (MAX_DONE_COUNT as u32 + 1))
    }

    /// Next time blinking toggles or counting ends
    pub fn next_change(&self) -> Option<Mono> {
        let done_at = self.done_at?;
        let count = self.count?;
        let blink = should_blink(Some(count));
        (MAX_DONE_COUNT - count + 1..=MAX_DONE_COUNT + 1)
            .find(|step| {
                MAX_DONE_COUNT
                    .checked_sub(*step)
                    .is_none_or(|c| should_blink(Some(c)) != blink)
            })
            .map(|step| done_at + DONE_COUNT_STEP * step as u32)
    }
}

pub struct ClockState<T> {
    type_id: ClockTypeId,
    name: Option<ClockName>,
    description: Option<ClockDescription>,
    initial_value: DurationEx,
    current_value: DurationEx,
    prev_value: DurationEx,
    /// Start time and value of a running clock
    running: Option<(Mono, DurationEx)>,
    mode: Mode,
    format: Format,
    pub with_decis: bool,
    app_tx: Option<AppEventTx>,
    done_count: DoneCount,
    phantom: PhantomData<T>,
}

pub struct ClockStateArgs {
    pub initial_value: Duration,
    pub current_value: Duration,
    pub with_decis: bool,
    pub app_tx: Option<AppEventTx>,
}

#[derive(PartialEq, Eq)]
pub(crate) struct ClockDisplay {
    format: Format,
    years: u64,
    days: u64,
    seconds: u64,
    decisecond: Option<u64>,
    blank: bool,
    done: bool,
}

impl ClockDisplay {
    pub(crate) fn new(
        duration: &impl ClockDuration,
        format: Format,
        with_decis: bool,
        blank: bool,
        done: bool,
    ) -> Self {
        Self {
            format,
            years: duration.years(),
            days: duration.days_mod(),
            seconds: duration.seconds(),
            decisecond: with_decis.then(|| duration.decis()),
            blank,
            done,
        }
    }
}

impl<T: ClockKind> ClockState<T> {
    pub(crate) fn display(&self, blink: bool) -> ClockDisplay {
        ClockDisplay::new(
            &self.current_value,
            self.format,
            self.with_decis,
            blink && should_blink(self.done_count.get()),
            self.is_done(),
        )
    }

    pub fn with_type_id(mut self, type_id: ClockTypeId) -> Self {
        self.type_id = type_id;
        self
    }

    pub fn with_name(mut self, name: ClockName) -> Self {
        self.name = Some(name);
        self
    }

    pub fn get_name_or_default(&self) -> ClockName {
        self.name
            .clone()
            .unwrap_or_else(|| ClockName::from(format!("{:?}", self.type_id)))
    }

    pub fn set_name(&mut self, name: ClockName) {
        self.name = Some(name);
    }

    pub fn set_description(&mut self, description: ClockDescription) {
        self.description = Some(description);
    }

    pub fn get_type_id(&self) -> &ClockTypeId {
        &self.type_id
    }

    pub fn get_mode(&self) -> &Mode {
        &self.mode
    }

    fn set_mode(&mut self, mode: Mode) {
        self.running = (mode == Mode::Tick).then_some((Mono::now(), self.current_value));
        self.mode = mode;
    }

    pub fn run(&mut self) {
        self.sync();
        self.set_mode(Mode::Tick);
    }

    pub fn is_running(&self) -> bool {
        self.mode == Mode::Tick
    }

    pub fn toggle_pause(&mut self) {
        let was_running = self.is_running();
        self.sync();
        // finished just now
        if was_running && self.is_done() {
            return;
        }
        self.set_mode(if was_running { Mode::Pause } else { Mode::Tick });
    }

    /// Updates `current_value` of a running clock and the `done` state
    pub fn sync(&mut self) {
        let now = Mono::now();
        if let Some((start, value)) = self.running {
            self.current_value = T::advance(value, now.since(start));
            if T::is_finished(&self.current_value) {
                self.done_count
                    .start(start + T::until_finished(value.into()));
                self.done();
            }
            self.update_format();
        }
        self.done_count.sync();
    }

    /// Restarts a running clock at its current value, skipping the time since the last `sync`
    pub fn rebase(&mut self) {
        if self.running.is_some() {
            self.set_mode(Mode::Tick);
        }
    }

    /// Time a running clock finishes
    pub fn deadline(&self) -> Option<Mono> {
        self.running
            .map(|(start, value)| start + T::until_finished(value.into()))
    }

    /// Next time the digits of a running clock change
    pub fn next_step(&self) -> Option<Mono> {
        let (start, value) = self.running?;
        let current = Duration::from(self.current_value);
        let elapsed = current.abs_diff(value.into());
        let unit = if self.with_decis {
            ONE_DECI_SECOND
        } else {
            ONE_SECOND
        };
        Some(start + elapsed + T::until_step(current, unit))
    }

    /// Next time blinking toggles or `done_count` ends
    pub fn next_done_count_change(&self) -> Option<Mono> {
        self.done_count.next_change()
    }

    /// Time `done_count` ends (see `is_done_counted`)
    pub fn done_count_end(&self) -> Option<Mono> {
        self.done_count.end()
    }

    pub fn get_format(&self) -> &Format {
        &self.format
    }

    pub fn get_initial_value(&self) -> &DurationEx {
        &self.initial_value
    }

    pub fn set_initial_value(&mut self, duration: DurationEx) {
        self.initial_value = duration;
    }

    pub fn get_current_value(&self) -> &DurationEx {
        &self.current_value
    }

    pub fn set_current_value(&mut self, duration: DurationEx) {
        self.current_value = duration;
        if self.running.is_some() {
            self.set_mode(Mode::Tick);
        }
        self.update_format();
    }

    pub fn get_prev_value(&self) -> &DurationEx {
        &self.prev_value
    }

    pub fn toggle_edit(&mut self) {
        self.sync();
        let mode = match self.mode.clone() {
            Mode::Editable(_, prev) => {
                let p = *prev;
                // Update `Mode`
                // 1. `Done` -> `Pause`
                if p == Mode::Done && self.current_value.gt(&Duration::ZERO.into()) {
                    Mode::Pause
                }
                // 2. `_` -> `Done` ?
                else if p != Mode::Done && self.current_value.eq(&Duration::ZERO.into()) {
                    Mode::Done
                }
                // 3. `_` -> `_` (no change)
                else {
                    p
                }
            }
            mode => {
                // store prev. value
                self.prev_value = self.current_value;
                if self.format <= Format::Ss {
                    Mode::Editable(Time::Seconds, Box::new(mode))
                } else {
                    Mode::Editable(Time::Minutes, Box::new(mode))
                }
            }
        };
        self.set_mode(mode);
    }

    fn edit_current_up(&mut self, times: u32) {
        let count_value = count_by_mode(times, self.get_mode());

        if self
            .get_current_value()
            .le(&MAX_DURATION.saturating_sub(count_value).into())
        {
            self.current_value = self.get_current_value().saturating_add(count_value.into());
            self.update_format();
        }
    }

    fn edit_current_down(&mut self, times: u32) {
        let count_value = count_by_mode(times, self.get_mode()).into();

        self.current_value = self.get_current_value().saturating_sub(count_value);

        self.update_format();
        let updated_format = *self.get_format();
        self.downgrade_mode_by_format(&updated_format);
    }

    pub fn is_edit_mode(&self) -> bool {
        matches!(self.mode, Mode::Editable(_, _))
    }

    // Circulating to next `Mode::Editable`
    // (Deciseconds ->) -> Seconds -> Minutes -> Hours → Days → Years
    // Note: next mode depends on `with_decis` and current format
    fn edit_mode_next(&mut self) {
        let mode = self.mode.clone();
        self.mode = match mode {
            Mode::Editable(Time::Decis, prev) => Mode::Editable(Time::Seconds, prev),
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::Ss && self.with_decis => {
                Mode::Editable(Time::Decis, prev)
            }
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::Ss => {
                Mode::Editable(Time::Seconds, prev)
            }
            Mode::Editable(Time::Seconds, prev) => Mode::Editable(Time::Minutes, prev),
            Mode::Editable(Time::Minutes, prev)
                if self.format <= Format::MmSs && self.with_decis =>
            {
                Mode::Editable(Time::Decis, prev)
            }
            Mode::Editable(Time::Minutes, prev) if self.format <= Format::MmSs => {
                Mode::Editable(Time::Seconds, prev)
            }
            Mode::Editable(Time::Minutes, prev) => Mode::Editable(Time::Hours, prev),
            Mode::Editable(Time::Hours, prev) => Mode::Editable(Time::Days, prev),
            Mode::Editable(Time::Days, prev) => Mode::Editable(Time::Years, prev),
            Mode::Editable(Time::Years, prev) if self.with_decis => {
                Mode::Editable(Time::Decis, prev)
            }
            Mode::Editable(Time::Years, prev) => Mode::Editable(Time::Seconds, prev),
            _ => mode,
        };
        self.update_format();
    }

    // Circulating to previous `Mode::Editable`
    // Years -> Days -> Hours → Minutes → Seconds (→ Deciseconds)
    // Note: previous mode depends on `with_decis` and current format
    fn edit_mode_prev(&mut self) {
        let mode = self.mode.clone();
        self.mode = match mode {
            Mode::Editable(Time::Decis, prev) if self.format <= Format::Ss => {
                Mode::Editable(Time::Seconds, prev)
            }
            Mode::Editable(Time::Decis, prev) if self.format <= Format::MmSs => {
                Mode::Editable(Time::Minutes, prev)
            }
            Mode::Editable(Time::Decis, prev) if self.format <= Format::HhMmSs => {
                Mode::Editable(Time::Hours, prev)
            }
            Mode::Editable(Time::Decis, prev) if self.format <= Format::DddHhMmSs => {
                Mode::Editable(Time::Days, prev)
            }
            Mode::Editable(Time::Decis, prev) => Mode::Editable(Time::Years, prev),
            Mode::Editable(Time::Seconds, prev) if self.with_decis => {
                Mode::Editable(Time::Decis, prev)
            }
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::Ss => {
                Mode::Editable(Time::Seconds, prev)
            }
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::MmSs => {
                Mode::Editable(Time::Minutes, prev)
            }
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::HhMmSs => {
                Mode::Editable(Time::Hours, prev)
            }
            Mode::Editable(Time::Seconds, prev) if self.format <= Format::DddHhMmSs => {
                Mode::Editable(Time::Days, prev)
            }
            Mode::Editable(Time::Seconds, prev) => Mode::Editable(Time::Years, prev),
            Mode::Editable(Time::Minutes, prev) => Mode::Editable(Time::Seconds, prev),
            Mode::Editable(Time::Hours, prev) => Mode::Editable(Time::Minutes, prev),
            Mode::Editable(Time::Days, prev) => Mode::Editable(Time::Hours, prev),
            Mode::Editable(Time::Years, prev) => Mode::Editable(Time::Days, prev),
            _ => mode,
        };
        self.update_format();
    }

    // Note: Since `Format` does not include `deciseconds` for different reason,
    // `Mode::Editable` can be downgraded up to `Time::Seconds` (but not to `Time::Decis`)
    fn downgrade_mode_by_format(&mut self, format: &Format) {
        let mode = self.mode.clone();
        let time = time_by_format(format);
        self.mode = match mode {
            Mode::Editable(Time::Years, prev) if format <= &Format::DddHhMmSs => {
                Mode::Editable(time, prev)
            }
            Mode::Editable(Time::Days, prev) if format <= &Format::HhMmSs => {
                Mode::Editable(time, prev)
            }
            Mode::Editable(Time::Hours, prev) if format <= &Format::MmSs => {
                Mode::Editable(time, prev)
            }
            Mode::Editable(Time::Minutes, prev) if format <= &Format::Ss => {
                Mode::Editable(time, prev)
            }
            _ => mode,
        }
    }

    pub fn reset(&mut self) {
        self.set_mode(Mode::Initial);
        self.current_value = self.initial_value;
        self.done_count = DoneCount::default();
        self.update_format();
    }

    pub fn is_done(&self) -> bool {
        self.mode == Mode::Done
    }

    pub fn is_done_counted(&self) -> bool {
        self.is_done() && self.done_count.get().is_none()
    }

    pub fn done_at(&self) -> Option<Mono> {
        self.done_count.done_at()
    }

    fn done(&mut self) {
        if !self.is_done() {
            self.set_mode(Mode::Done);
            let type_id = self.get_type_id().clone();
            let name = self.get_name_or_default();
            let description = self.description.clone();
            if let Some(tx) = &self.app_tx {
                _ = tx.send(AppEvent::ClockDone(type_id, name, description));
            };
        }
    }

    fn update_format(&mut self) {
        let d: &DurationEx = self.get_current_value();
        self.format = format_by_duration(d);
    }
}

#[derive(Debug, Clone)]
pub struct Countdown {}

impl ClockKind for Countdown {
    fn advance(value: DurationEx, elapsed: Duration) -> DurationEx {
        value.saturating_sub(elapsed.into())
    }

    fn is_finished(value: &DurationEx) -> bool {
        value.eq(&Duration::ZERO.into())
    }

    fn until_finished(value: Duration) -> Duration {
        value
    }

    fn until_step(value: Duration, unit: Duration) -> Duration {
        (rem(value, unit) + STEP_DELAY).min(value)
    }
}

impl ClockState<Countdown> {
    pub fn new(args: ClockStateArgs) -> Self {
        let ClockStateArgs {
            initial_value,
            current_value,
            with_decis,
            app_tx,
        } = args;
        let mut instance = Self {
            type_id: ClockTypeId::Countdown,
            name: None,
            description: None,
            initial_value: initial_value.into(),
            current_value: current_value.into(),
            prev_value: current_value.into(),
            running: None,
            mode: if current_value == Duration::ZERO {
                Mode::Done
            } else if current_value == initial_value {
                Mode::Initial
            } else {
                Mode::Pause
            },
            format: Format::S,
            with_decis,
            app_tx,
            done_count: DoneCount::default(),
            phantom: PhantomData,
        };
        // update format once
        instance.update_format();
        instance
    }

    /// Time a running countdown reaches `value`
    fn time_at(&self, value: Duration) -> Option<Mono> {
        let (start, v0) = self.running?;
        Duration::from(v0)
            .checked_sub(value)
            .map(|elapsed| start + elapsed)
    }

    /// Next time a progress bar of `width` cells changes
    pub fn next_progress_step(&self, width: u16) -> Option<Mono> {
        let initial = Duration::from(self.initial_value);
        let elapsed = initial.saturating_sub(self.current_value.into());
        let step = progressbar::next_step(elapsed.as_millis(), initial.as_millis(), width)?;
        self.time_at(initial.saturating_sub(Duration::from_millis(step as u64)))
    }

    pub fn get_percentage_done(&self) -> u16 {
        if Duration::is_zero(&self.initial_value.into()) {
            return 0;
        }

        let elapsed = self.initial_value.saturating_sub(self.current_value);

        (elapsed.millis() * 100 / self.initial_value.millis()) as u16
    }

    pub fn edit_next(&mut self) {
        self.edit_mode_next();
    }

    pub fn edit_prev(&mut self) {
        self.edit_mode_prev();
    }

    pub fn edit_up(&mut self) {
        self.edit_current_up(1);
    }

    pub fn edit_down(&mut self) {
        self.edit_current_down(1);
    }

    pub fn edit_jump_up(&mut self) {
        self.edit_current_up(10);
    }

    pub fn edit_jump_down(&mut self) {
        self.edit_current_down(10);
    }
}

#[derive(Debug, Clone)]
pub struct Timer {}

impl ClockKind for Timer {
    fn advance(value: DurationEx, elapsed: Duration) -> DurationEx {
        value.saturating_add(elapsed.into())
    }

    fn is_finished(value: &DurationEx) -> bool {
        value.ge(&MAX_DURATION.into())
    }

    fn until_finished(value: Duration) -> Duration {
        MAX_DURATION.saturating_sub(value)
    }

    fn until_step(value: Duration, unit: Duration) -> Duration {
        (unit - rem(value, unit)).min(Self::until_finished(value))
    }
}

impl ClockState<Timer> {
    pub fn new(args: ClockStateArgs) -> Self {
        let ClockStateArgs {
            initial_value,
            current_value,
            with_decis,
            app_tx,
        } = args;
        let mut instance = Self {
            type_id: ClockTypeId::Timer,
            name: None,
            description: None,
            initial_value: initial_value.into(),
            current_value: current_value.into(),
            prev_value: current_value.into(),
            running: None,
            mode: if current_value == initial_value {
                Mode::Initial
            } else if current_value >= MAX_DURATION {
                Mode::Done
            } else {
                Mode::Pause
            },
            format: Format::S,
            with_decis,
            app_tx,
            done_count: DoneCount::default(),
            phantom: PhantomData,
        };
        // update format once
        instance.update_format();
        instance
    }

    pub fn edit_next(&mut self) {
        self.edit_mode_next();
    }

    pub fn edit_prev(&mut self) {
        self.edit_mode_prev();
    }

    pub fn edit_up(&mut self) {
        self.edit_current_up(1);
    }

    pub fn edit_down(&mut self) {
        self.edit_current_down(1);
    }

    pub fn edit_jump_up(&mut self) {
        self.edit_current_up(10);
    }

    pub fn edit_jump_down(&mut self) {
        self.edit_current_down(10);
    }
}

pub struct ClockWidget<T>
where
    T: std::fmt::Debug,
{
    style: DigitStyle,
    blink: bool,
    phantom: PhantomData<T>,
}

impl<T> ClockWidget<T>
where
    T: std::fmt::Debug,
{
    pub fn new(style: DigitStyle, blink: bool) -> Self {
        Self {
            style,
            blink,
            phantom: PhantomData,
        }
    }

    pub fn get_width(&self, format: &Format, with_decis: bool) -> u16 {
        clock_horizontal_lengths(format, with_decis).iter().sum()
    }

    pub fn get_height(&self) -> u16 {
        DIGIT_HEIGHT
    }
}

/// Helper to check whether to blink the clock while rendering.
/// Its logic is based on a given `count` value.
pub fn should_blink(count_value: Option<u64>) -> bool {
    // Example:
    // if `RANGE_OF_DONE_COUNT` is 4
    // then for ranges `0..4`, `8..12` etc. it will return `true`
    count_value
        .map(|b| (b % (RANGE_OF_DONE_COUNT * 2)) < RANGE_OF_DONE_COUNT)
        .unwrap_or(false)
}

// Helper to get horizontal lengths of a clock
// depending on given `Format` and `with_decis` params
pub fn clock_horizontal_lengths(format: &Format, with_decis: bool) -> Vec<u16> {
    let add_decis = |mut lengths: Vec<u16>, with_decis: bool| -> Vec<u16> {
        if with_decis {
            lengths.extend_from_slice(&[
                DOT_WIDTH,   // .
                DIGIT_WIDTH, // ds
            ])
        }
        lengths
    };

    const LABEL_WIDTH: u16 = DIGIT_LABEL_WIDTH + DIGIT_SPACE_WIDTH;

    match format {
        Format::YyyyDddHhMmSs => add_decis(
            vec![
                FOUR_DIGITS_WIDTH,  // y_y_y_y
                LABEL_WIDTH,        // _l__
                THREE_DIGITS_WIDTH, // d_d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YyyyDdHhMmSs => add_decis(
            vec![
                FOUR_DIGITS_WIDTH, // y_y_y_y
                LABEL_WIDTH,       // _l__
                TWO_DIGITS_WIDTH,  // d_d
                LABEL_WIDTH,       // _l__
                TWO_DIGITS_WIDTH,  // h_h
                COLON_WIDTH,       // :
                TWO_DIGITS_WIDTH,  // m_m
                COLON_WIDTH,       // :
                TWO_DIGITS_WIDTH,  // s_s
            ],
            with_decis,
        ),
        Format::YyyyDHhMmSs => add_decis(
            vec![
                FOUR_DIGITS_WIDTH, // y_y_y_y
                LABEL_WIDTH,       // _l__
                DIGIT_WIDTH,       // d
                LABEL_WIDTH,       // _l__
                TWO_DIGITS_WIDTH,  // h_h
                COLON_WIDTH,       // :
                TWO_DIGITS_WIDTH,  // m_m
                COLON_WIDTH,       // :
                TWO_DIGITS_WIDTH,  // s_s
            ],
            with_decis,
        ),
        Format::YyyDddHhMmSs => add_decis(
            vec![
                THREE_DIGITS_WIDTH, // y_y_y
                LABEL_WIDTH,        // _l__
                THREE_DIGITS_WIDTH, // d_d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YyyDdHhMmSs => add_decis(
            vec![
                THREE_DIGITS_WIDTH, // y_y_y
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YyyDHhMmSs => add_decis(
            vec![
                THREE_DIGITS_WIDTH, // y_y_y
                LABEL_WIDTH,        // _l__
                DIGIT_WIDTH,        // d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YyDddHhMmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH,   // y_y
                LABEL_WIDTH,        // _l__
                THREE_DIGITS_WIDTH, // d_d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YyDdHhMmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // y_y
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // d_d
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::YyDHhMmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // y_y
                LABEL_WIDTH,      // _l__
                DIGIT_WIDTH,      // d
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::YDddHhMmSs => add_decis(
            vec![
                DIGIT_WIDTH,        // Y
                LABEL_WIDTH,        // _l__
                THREE_DIGITS_WIDTH, // d_d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::YDdHhMmSs => add_decis(
            vec![
                DIGIT_WIDTH,      // Y
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // d_d
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::YDHhMmSs => add_decis(
            vec![
                DIGIT_WIDTH,      // Y
                LABEL_WIDTH,      // _l__
                DIGIT_WIDTH,      // d
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),

        Format::DddHhMmSs => add_decis(
            vec![
                THREE_DIGITS_WIDTH, // d_d_d
                LABEL_WIDTH,        // _l__
                TWO_DIGITS_WIDTH,   // h_h
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // m_m
                COLON_WIDTH,        // :
                TWO_DIGITS_WIDTH,   // s_s
            ],
            with_decis,
        ),
        Format::DdHhMmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // d_d
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::DHhMmSs => add_decis(
            vec![
                DIGIT_WIDTH,      // D
                LABEL_WIDTH,      // _l__
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::HhMmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // h_h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::HMmSs => add_decis(
            vec![
                DIGIT_WIDTH,      // h
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::MmSs => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // m_m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::MSs => add_decis(
            vec![
                DIGIT_WIDTH,      // m
                COLON_WIDTH,      // :
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::Ss => add_decis(
            vec![
                TWO_DIGITS_WIDTH, // s_s
            ],
            with_decis,
        ),
        Format::S => add_decis(
            vec![
                DIGIT_WIDTH, // s
            ],
            with_decis,
        ),
    }
}

// State to render a clock
pub struct RenderClockState<'a, D: ClockDuration> {
    pub format: Format,
    pub editable_time: Option<Time>,
    pub with_decis: bool,
    pub symbol: &'a str,
    pub widths: Vec<u16>,
    pub duration: D,
}

// Helper to render a clock
pub fn render_clock<D: ClockDuration>(area: Rect, buf: &mut Buffer, state: RenderClockState<D>) {
    let RenderClockState {
        format,
        with_decis,
        symbol,
        widths,
        editable_time,
        duration,
    } = state;

    let width = widths.iter().sum();
    let area = area.centered_horizontally(Constraint::Length(width));

    let edit_years = matches!(editable_time, Some(Time::Years));
    let edit_days = matches!(editable_time, Some(Time::Days));
    let edit_hours = matches!(editable_time, Some(Time::Hours));
    let edit_minutes = matches!(editable_time, Some(Time::Minutes));
    let edit_secs = matches!(editable_time, Some(Time::Seconds));
    let edit_decis = matches!(editable_time, Some(Time::Decis));

    let render_four_digits = |d1, d2, d3, d4, editable, area, buf: &mut Buffer| {
        let [a1, a2, a3, a4] = Layout::horizontal(Constraint::from_lengths([
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH,
        ]))
        .areas(area);
        Digit::new(d1, editable, symbol).render(a1, buf);
        Digit::new(d2, editable, symbol).render(a2, buf);
        Digit::new(d3, editable, symbol).render(a3, buf);
        Digit::new(d4, editable, symbol).render(a4, buf);
    };

    let render_three_digits = |d1, d2, d3, editable, area, buf: &mut Buffer| {
        let [a1, a2, a3] = Layout::horizontal(Constraint::from_lengths([
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH,
        ]))
        .areas(area);
        Digit::new(d1, editable, symbol).render(a1, buf);
        Digit::new(d2, editable, symbol).render(a2, buf);
        Digit::new(d3, editable, symbol).render(a3, buf);
    };

    let render_two_digits = |d1, d2, editable, area, buf: &mut Buffer| {
        let [a1, a2] = Layout::horizontal(Constraint::from_lengths([
            DIGIT_WIDTH + DIGIT_SPACE_WIDTH,
            DIGIT_WIDTH,
        ]))
        .areas(area);
        Digit::new(d1, editable, symbol).render(a1, buf);
        Digit::new(d2, editable, symbol).render(a2, buf);
    };

    let render_colon = |area, buf: &mut Buffer| {
        Colon::new(symbol).render(area, buf);
    };

    let render_dot = |area, buf: &mut Buffer| {
        Dot::new(symbol).render(area, buf);
    };

    let render_yyyy = |area, buf| {
        render_four_digits(
            (duration.years() / 1000) % 10,
            (duration.years() / 100) % 10,
            (duration.years() / 10) % 10,
            duration.years() % 10,
            edit_years,
            area,
            buf,
        );
    };

    let render_yyy = |area, buf| {
        render_three_digits(
            (duration.years() / 100) % 10,
            (duration.years() / 10) % 10,
            duration.years() % 10,
            edit_years,
            area,
            buf,
        );
    };

    let render_yy = |area, buf| {
        render_two_digits(
            (duration.years() / 10) % 10,
            duration.years() % 10,
            edit_years,
            area,
            buf,
        );
    };

    let render_y = |area, buf| {
        Digit::new(duration.years() % 10, edit_years, symbol).render(area, buf);
    };

    let render_ddd = |area, buf| {
        render_three_digits(
            (duration.days_mod() / 100) % 10,
            (duration.days_mod() / 10) % 10,
            duration.days_mod() % 10,
            edit_days,
            area,
            buf,
        );
    };

    let render_dd = |area, buf| {
        render_two_digits(
            (duration.days_mod() / 10) % 10,
            duration.days_mod() % 10,
            edit_days,
            area,
            buf,
        );
    };

    let render_d = |area, buf| {
        Digit::new(duration.days_mod() % 10, edit_days, symbol).render(area, buf);
    };

    let render_hh = |area, buf| {
        render_two_digits(
            duration.hours_mod() / 10,
            duration.hours_mod() % 10,
            edit_hours,
            area,
            buf,
        );
    };

    let render_h = |area, buf| {
        Digit::new(duration.hours_mod() % 10, edit_hours, symbol).render(area, buf);
    };

    let render_mm = |area, buf| {
        render_two_digits(
            duration.minutes_mod() / 10,
            duration.minutes_mod() % 10,
            edit_minutes,
            area,
            buf,
        );
    };

    let render_m = |area, buf| {
        Digit::new(duration.minutes_mod() % 10, edit_minutes, symbol).render(area, buf);
    };

    let render_ss = |area, buf| {
        render_two_digits(
            duration.seconds_mod() / 10,
            duration.seconds_mod() % 10,
            edit_secs,
            area,
            buf,
        );
    };

    let render_s = |area, buf| {
        Digit::new(duration.seconds_mod() % 10, edit_secs, symbol).render(area, buf);
    };

    let render_ds = |area, buf| {
        Digit::new(duration.decis(), edit_decis, symbol).render(area, buf);
    };

    let render_label = |l: &str, area, buf: &mut Buffer| {
        Span::styled(
            format!(" {l}").to_uppercase(),
            Style::default().add_modifier(Modifier::BOLD),
        )
        .render(area, buf);
    };

    let render_label_y = |area, buf| {
        render_label("Y", area, buf);
    };

    let render_label_d = |area, buf| {
        render_label("D", area, buf);
    };

    match format {
        Format::YyyyDddHhMmSs if with_decis => {
            let [y_y_y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyyDddHhMmSs => {
            let [y_y_y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyyyDdHhMmSs if with_decis => {
            let [y_y_y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyyDdHhMmSs => {
            let [y_y_y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyyyDHhMmSs if with_decis => {
            let [y_y_y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyyDHhMmSs => {
            let [y_y_y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyyy(y_y_y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyyDddHhMmSs if with_decis => {
            let [y_y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyDddHhMmSs => {
            let [y_y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyyDdHhMmSs if with_decis => {
            let [y_y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyDdHhMmSs => {
            let [y_y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyyDHhMmSs if with_decis => {
            let [y_y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyyDHhMmSs => {
            let [y_y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yyy(y_y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyDddHhMmSs if with_decis => {
            let [y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyDddHhMmSs => {
            let [y_y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyDdHhMmSs if with_decis => {
            let [y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyDdHhMmSs => {
            let [y_y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YyDHhMmSs if with_decis => {
            let [y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YyDHhMmSs => {
            let [y_y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_yy(y_y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YDddHhMmSs if with_decis => {
            let [y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YDddHhMmSs => {
            let [y, ly, d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YDdHhMmSs if with_decis => {
            let [y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YDdHhMmSs => {
            let [y, ly, d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::YDHhMmSs if with_decis => {
            let [y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::YDHhMmSs => {
            let [y, ly, d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_y(y, buf);
            render_label_y(ly, buf);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::DddHhMmSs if with_decis => {
            let [d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::DddHhMmSs => {
            let [d_d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_ddd(d_d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::DdHhMmSs if with_decis => {
            let [d_d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::DdHhMmSs => {
            let [d_d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_dd(d_d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::DHhMmSs if with_decis => {
            let [d, ld, h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::DHhMmSs => {
            let [d, ld, h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_d(d, buf);
            render_label_d(ld, buf);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::HhMmSs if with_decis => {
            let [h_h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::HhMmSs => {
            let [h_h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_hh(h_h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::HMmSs if with_decis => {
            let [h, c_hm, m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_h(h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::HMmSs => {
            let [h, c_hm, m_m, c_ms, s_s] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_h(h, buf);
            render_colon(c_hm, buf);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::MmSs if with_decis => {
            let [m_m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::MmSs => {
            let [m_m, c_ms, s_s] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_mm(m_m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::MSs if with_decis => {
            let [m, c_ms, s_s, dot, ds] =
                Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_m(m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::MSs => {
            let [m, c_ms, s_s] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_m(m, buf);
            render_colon(c_ms, buf);
            render_ss(s_s, buf);
        }
        Format::Ss if state.with_decis => {
            let [s_s, dot, ds] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_ss(s_s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::Ss => {
            let [s_s] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_ss(s_s, buf);
        }
        Format::S if with_decis => {
            let [s, dot, ds] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_s(s, buf);
            render_dot(dot, buf);
            render_ds(ds, buf);
        }
        Format::S => {
            let [s] = Layout::horizontal(Constraint::from_lengths(widths)).areas(area);
            render_s(s, buf);
        }
    }
}

impl<T> StatefulWidget for ClockWidget<T>
where
    T: std::fmt::Debug + ClockKind,
{
    type State = ClockState<T>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let with_decis = state.with_decis;
        let format = state.format;
        let widths = clock_horizontal_lengths(&format, with_decis);

        // To simulate a blink effect, just use an "empty" symbol (string)
        // It's "empty" all digits and creates an "empty" render area
        let symbol = if self.blink && should_blink(state.done_count.get()) {
            " "
        } else {
            self.style.get_digit_symbol()
        };

        let render_state = RenderClockState {
            with_decis,
            duration: state.current_value,
            editable_time: match state.get_mode() {
                Mode::Editable(time, _) => Some(*time),
                _ => None,
            },
            format,
            symbol,
            widths,
        };
        render_clock(area, buf, render_state);
    }
}
