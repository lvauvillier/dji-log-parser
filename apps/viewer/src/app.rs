//! The app: the session, the jobs and what happens between frames. Drawing is in `shell.rs`.

use std::sync::Arc;

use flight_commands::{Apply, Call, CommandError, Dispatched, Session, Source};
use flight_store::{MemoryBackend, NoKeychains};
use serde_json::json;

use crate::jobs::{Ended, Jobs};
use crate::panels::{self, Pane};
use crate::ui::widgets::Tone;
use crate::{files, shell, theme};

/// What a job brings back
pub enum Done {
    /// The file picker closed, with a file or not
    Picked(Option<Source>),
    /// A dropped file, or one given at launch, was read
    Read(Result<Source, String>),
    /// The work of a command ended: to apply to the session
    Ran {
        id: String,
        done: Result<Apply, CommandError>,
    },
}

pub struct Toast {
    pub message: String,
    pub tone: Tone,
    /// `egui` time when it goes away
    pub until: f64,
}

pub struct ViewerApp {
    pub session: Session,
    pub tree: egui_tiles::Tree<Pane>,
    pub toasts: Vec<Toast>,
    /// What runs now, shown in the top bar
    pub activity: Option<String>,
    jobs: Jobs<Done>,
    /// Where to put the playhead once the flight is open
    open_at: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    screenshot: Option<Screenshot>,
}

impl ViewerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        // The page has one thread: the backend is shared without being Send there
        #[cfg_attr(
            target_arch = "wasm32",
            expect(clippy::arc_with_non_send_sync, reason = "one thread on the web")
        )]
        let backend = Arc::new(MemoryBackend::new(NoKeychains));
        #[allow(unused_mut)]
        let mut app = ViewerApp {
            session: Session::new(backend),
            tree: panels::default_layout(),
            toasts: Vec::new(),
            activity: None,
            jobs: Jobs::new(&cc.egui_ctx),
            open_at: None,
            #[cfg(not(target_arch = "wasm32"))]
            screenshot: None,
        };
        #[cfg(not(target_arch = "wasm32"))]
        app.launch_options();
        app
    }

    /// `VIEWER_OPEN` (a log), `VIEWER_AT` (seconds) and `VIEWER_SCREENSHOT` (a PNG, then quit):
    /// visual checks without a person
    #[cfg(not(target_arch = "wasm32"))]
    fn launch_options(&mut self) {
        use std::env::var_os;

        if let Some(path) = var_os("VIEWER_OPEN") {
            let path = std::path::PathBuf::from(path);
            self.activity = Some(format!("Reading {}", path.display()));
            let read = files::read(path);
            self.jobs.spawn(async move { Done::Read(read.await) });
        }
        self.open_at = var_os("VIEWER_AT").and_then(|t| t.to_str()?.parse().ok());
        self.screenshot = var_os("VIEWER_SCREENSHOT").map(|path| Screenshot {
            path: path.into(),
            settled_frames: 0,
            taken: false,
        });
    }

    /// Runs a command: at once, or as a job whose result is applied when it ends
    pub fn dispatch(&mut self, call: Call) {
        let id = call.id.clone();
        match self.session.dispatch(call) {
            Dispatched::Done(result) => self.finished(&id, result),
            Dispatched::Work(work) => self.jobs.spawn(async move {
                Done::Ran {
                    id,
                    done: work.await,
                }
            }),
        }
    }

    /// Asks the user for a log, then opens it
    pub fn pick(&mut self) {
        let pick = files::pick();
        self.jobs.spawn(async move { Done::Picked(pick.await) });
    }

    pub fn is_busy(&self) -> bool {
        self.jobs.is_busy()
    }

    fn open(&mut self, source: Source) {
        self.activity = Some(format!("Opening {}", source.name));
        self.dispatch(Call::new("flight_open", json!({})).with_source(source));
    }

    fn ended(&mut self, ended: Ended<Done>) {
        match ended {
            Ok(Done::Picked(Some(source)) | Done::Read(Ok(source))) => self.open(source),
            Ok(Done::Picked(None)) => {}
            Ok(Done::Read(Err(error))) | Err(error) => {
                self.activity = None;
                self.toast(error, Tone::Error);
            }
            Ok(Done::Ran { id, done }) => {
                let result = self.session.apply(done);
                self.finished(&id, result);
            }
        }
    }

    fn finished(&mut self, id: &str, result: Result<serde_json::Value, CommandError>) {
        if id == "flight_open" {
            self.activity = None;
            if let (Ok(_), Some(t)) = (&result, self.open_at.take()) {
                self.dispatch(Call::new("playback_seek", json!({ "t": t })));
            }
        }
        if let Err(error) = result {
            self.toast(error.for_people(), Tone::Error);
        }
    }

    pub fn toast(&mut self, message: String, tone: Tone) {
        self.toasts.push(Toast {
            message,
            tone,
            // Set on the next frame, which knows the time
            until: f64::NAN,
        });
    }

    /// Files dropped on the window: one flight at a time
    fn dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        let mut dropped = dropped.into_iter();
        if let Some(file) = dropped.next() {
            let read = files::dropped(file);
            self.activity = Some("Reading the file".into());
            self.jobs.spawn(async move { Done::Read(read.await) });
        }
        if dropped.next().is_some() {
            self.toast(
                "One flight at a time: the first file is opened.".into(),
                Tone::Neutral,
            );
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let open = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
        if ctx.input_mut(|i| i.consume_shortcut(&open)) {
            self.pick();
        }
        let typing = ctx.egui_wants_keyboard_input();
        if !typing
            && self.session.flight().is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            let id = if self.session.is_playing() {
                "playback_pause"
            } else {
                "playback_play"
            };
            self.dispatch(Call::new(id, json!({})));
        }
    }

    fn expire_toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for toast in &mut self.toasts {
            if toast.until.is_nan() {
                let seconds = if toast.tone == Tone::Error { 10.0 } else { 5.0 };
                toast.until = now + seconds;
            }
        }
        self.toasts.retain(|toast| toast.until > now);
        if let Some(next) = self.toasts.iter().map(|t| t.until).reduce(f64::min) {
            ctx.request_repaint_after_secs((next - now) as f32);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn take_screenshot(&mut self, ctx: &egui::Context) {
        let Some(screenshot) = &mut self.screenshot else {
            return;
        };
        if screenshot.taken {
            return;
        }
        // Waits until the jobs end, then a few frames for the layout to settle
        if self.jobs.is_busy() {
            screenshot.settled_frames = 0;
            return;
        }
        screenshot.settled_frames += 1;
        if screenshot.settled_frames < 5 {
            ctx.request_repaint();
            return;
        }
        screenshot.taken = true;
        let path = screenshot.path.clone();
        let ctx_ = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
            egui::ScreenshotCallback::new(move |image| {
                if let Err(error) = files::write_png(&path, &image) {
                    eprintln!("{error}");
                }
                ctx_.send_viewport_cmd(egui::ViewportCommand::Close);
            }),
        ));
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Screenshot {
    path: std::path::PathBuf,
    settled_frames: u32,
    taken: bool,
}

impl eframe::App for ViewerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for ended in self.jobs.poll() {
            self.ended(ended);
        }
        self.dropped_files(ctx);
        self.shortcuts(ctx);
        if self.session.is_playing() {
            // A long frame (the window was hidden) doesn't jump the playhead
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            self.session.tick(f64::from(dt));
            ctx.request_repaint();
        }
        self.expire_toasts(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.take_screenshot(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        shell::ui(self, ui);
    }
}
