use crossterm::event::{Event as CrosstermEvent, EventStream, KeyEventKind};
use futures::{Stream, StreamExt};
use ratatui::layout::Position;
use std::pin::Pin;
use tokio::sync::mpsc;

use crate::common::{ClockDescription, ClockName, ClockTypeId};
use crate::mono::{Alarm, Mono};

#[derive(Clone, Debug)]
pub enum TuiEvent {
    Error,
    /// Scheduled wakeup (see `Events::next`)
    Tick,
    Crossterm(CrosstermEvent),
}

#[derive(Clone, Debug)]
pub enum AppEvent {
    ClockDone(ClockTypeId, ClockName, Option<ClockDescription>),
    SetCursor(Option<Position>),
}

pub type AppEventTx = mpsc::UnboundedSender<AppEvent>;
pub type AppEventRx = mpsc::UnboundedReceiver<AppEvent>;

pub struct Events {
    crossterm: Pin<Box<dyn Stream<Item = TuiEvent>>>,
    app_channel: (AppEventTx, AppEventRx),
    alarm: Alarm,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            crossterm: crossterm_stream(),
            app_channel: mpsc::unbounded_channel(),
            alarm: Alarm::new(),
        }
    }
}

pub enum Event {
    Terminal(TuiEvent),
    App(AppEvent),
}

impl Events {
    pub fn new() -> Self {
        Self::default()
    }

    /// Next terminal or app event, or a `TuiEvent::Tick` at `wakeup`
    pub async fn next(&mut self, wakeup: Option<Mono>) -> Option<Event> {
        let alarm = &self.alarm;
        let wakeup = async move {
            match wakeup {
                Some(at) => alarm.wait_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            Some(event) = self.crossterm.next() => Some(Event::Terminal(event)),
            Some(app_event) = self.app_channel.1.recv() => Some(Event::App(app_event)),
            () = wakeup => Some(Event::Terminal(TuiEvent::Tick)),
        }
    }

    pub fn get_app_event_tx(&self) -> AppEventTx {
        self.app_channel.0.clone()
    }
}

fn crossterm_stream() -> Pin<Box<dyn Stream<Item = TuiEvent>>> {
    Box::pin(
        EventStream::new()
            .fuse()
            // we are not interested in all events
            .filter_map(|result| async move {
                match result {
                    // filter `KeyEventKind::Press` out to ignore all the other `CrosstermEvent::Key` events
                    Ok(CrosstermEvent::Key(key)) => (key.kind == KeyEventKind::Press)
                        .then_some(TuiEvent::Crossterm(CrosstermEvent::Key(key))),
                    Ok(other) => Some(TuiEvent::Crossterm(other)),
                    Err(_) => Some(TuiEvent::Error),
                }
            }),
    )
}

pub trait TuiEventHandler {
    fn update(&mut self, _: TuiEvent) -> Option<TuiEvent>;
}
