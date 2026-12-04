use std::ops::Range;
use std::sync::Arc;

use flight_model::FlightLog;
use flight_store::{Backend, FlightId};
use serde_json::Value;

use crate::registry::command;
use crate::{
    Call, CommandError, CommandSpec, Dispatched, ErrorCode, Requires, Run, Unavailable, Work,
};

/// Slowest and fastest playback
pub const SPEEDS: Range<f64> = 0.1..10.0;

/// What the viewer, the CLI or the MCP server works on: the backend, the open flight and the
/// playback. View state (panel sizes, the layout) belongs to the viewer.
pub struct Session {
    backend: Arc<dyn Backend>,
    flight: Option<(FlightId, Arc<FlightLog>)>,
    /// Seconds since the first frame
    playhead: f64,
    playing: bool,
    speed: f64,
    selection: Option<Range<f64>>,
}

impl Session {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Session {
            backend,
            flight: None,
            playhead: 0.0,
            playing: false,
            speed: 1.0,
            selection: None,
        }
    }

    pub fn backend(&self) -> &Arc<dyn Backend> {
        &self.backend
    }

    pub fn flight(&self) -> Option<&Arc<FlightLog>> {
        self.flight.as_ref().map(|(_, log)| log)
    }

    pub fn flight_id(&self) -> Option<FlightId> {
        self.flight.as_ref().map(|(id, _)| *id)
    }

    pub fn playhead(&self) -> f64 {
        self.playhead
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn selection(&self) -> Option<Range<f64>> {
        self.selection.clone()
    }

    /// Whether a command can run now, and why not
    pub fn availability(&self, spec: &CommandSpec) -> Result<(), Unavailable> {
        match spec.requires {
            Requires::Nothing => Ok(()),
            Requires::OpenFlight if self.flight.is_some() => Ok(()),
            Requires::OpenFlight => Err(Unavailable {
                reason: "No flight is open.".into(),
                fix: "Open a flight log first.".into(),
            }),
        }
    }

    /// Dispatches a call: the result at once, or work to run then to apply
    pub fn dispatch(&mut self, call: Call) -> Dispatched {
        let Some(spec) = command(&call.id) else {
            return Dispatched::Done(Err(CommandError::new(
                ErrorCode::UnknownCommand,
                format!("no command `{}`", call.id),
            )));
        };
        if let Err(unavailable) = self.availability(spec) {
            return Dispatched::Done(Err(CommandError::new(
                ErrorCode::Unavailable,
                unavailable.reason,
            )
            .with_fix(unavailable.fix)));
        }
        match spec.run {
            Run::Now(run) => Dispatched::Done(run(self, &call)),
            Run::Later(start) => match start(self, call) {
                Ok(work) => Dispatched::Work(work),
                Err(error) => Dispatched::Done(Err(error)),
            },
        }
    }

    /// Applies the result of a command's work
    pub fn apply(
        &mut self,
        done: Result<crate::Apply, CommandError>,
    ) -> Result<Value, CommandError> {
        done.and_then(|apply| apply(self))
    }

    /// Runs a call to its end: for the CLI and the MCP server, which own their session
    pub async fn run(&mut self, call: Call) -> Result<Value, CommandError> {
        match self.dispatch(call) {
            Dispatched::Done(result) => result,
            Dispatched::Work(work) => {
                let done = work.await;
                self.apply(done)
            }
        }
    }

    /// Moves the playhead while playing: `dt` seconds of real time. True when it moved.
    pub fn tick(&mut self, dt: f64) -> bool {
        if !self.playing {
            return false;
        }
        let end = self.end();
        self.playhead = (self.playhead + dt * self.speed).min(end);
        if self.playhead >= end {
            self.playing = false;
        }
        true
    }

    fn end(&self) -> f64 {
        self.flight()
            .and_then(|log| log.timeline.t.last().copied())
            .unwrap_or(0.0)
    }

    fn start(&self) -> f64 {
        self.flight()
            .and_then(|log| log.timeline.t.first().copied())
            .unwrap_or(0.0)
    }

    // Changes made by the commands only

    pub(crate) fn set_flight(&mut self, id: FlightId, log: Arc<FlightLog>) {
        self.playhead = log.timeline.t.first().copied().unwrap_or(0.0);
        self.flight = Some((id, log));
        self.playing = false;
        self.selection = None;
    }

    pub(crate) fn close_flight(&mut self) {
        self.flight = None;
        self.playing = false;
        self.selection = None;
        self.playhead = 0.0;
    }

    /// The playhead, kept within the flight
    pub(crate) fn seek(&mut self, t: f64) -> f64 {
        self.playhead = t.clamp(self.start(), self.end());
        self.playhead
    }

    pub(crate) fn set_playing(&mut self, playing: bool) {
        // Playing from the end starts again
        if playing && self.playhead >= self.end() {
            self.playhead = self.start();
        }
        self.playing = playing;
    }

    pub(crate) fn set_speed(&mut self, speed: f64) -> f64 {
        self.speed = speed.clamp(SPEEDS.start, SPEEDS.end);
        self.speed
    }

    pub(crate) fn set_selection(&mut self, selection: Option<Range<f64>>) {
        self.selection = selection;
    }

    pub(crate) fn start_work(&self) -> Arc<dyn Backend> {
        Arc::clone(&self.backend)
    }
}

/// Starts the work of a command that runs later
pub(crate) fn work<F>(future: F) -> Work
where
    F: std::future::Future<Output = Result<crate::Apply, CommandError>> + MaybeSend + 'static,
{
    Box::pin(future)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) trait MaybeSend: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_arch = "wasm32")]
pub(crate) trait MaybeSend {}
#[cfg(target_arch = "wasm32")]
impl<T> MaybeSend for T {}
