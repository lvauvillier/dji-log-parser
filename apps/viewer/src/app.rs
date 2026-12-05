//! The app: the session, the jobs and what happens between frames. Drawing is in `shell.rs`.

use std::sync::Arc;

use flight_commands::{Apply, Call, CommandError, Dispatched, ErrorCode, Session, Source};
use flight_store::{DjiApi, MemoryBackend, NoKeychains};
use serde_json::json;

use crate::jobs::{Ended, Jobs};
use crate::key::{self, Key};
use crate::layouts::{Layouts, Removed};
use crate::panels::charts::ChartsView;
use crate::panels::map::MapView;
use crate::panels::Template;
use crate::settings::{Action, KeyState, Settings};
use crate::ui::widgets::Tone;
use crate::units::Units;
use crate::{files, shell, theme};

/// Where the web build asks for keychains: a proxy to the DJI API on the page's own server
#[cfg(target_arch = "wasm32")]
const WEB_KEYCHAINS_ENDPOINT: &str = "/dji-api/keychains";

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
    KeyLoaded(Result<Option<Key>, String>),
    KeySaved(Result<Key, String>),
    KeyRemoved(Result<(), String>),
}

pub struct Toast {
    pub message: String,
    pub tone: Tone,
    /// `egui` time when it goes away
    pub until: f64,
    /// What its Undo button puts back
    pub undo: Option<Removed>,
}

/// Where the units are saved
const UNITS_KEY: &str = "units";
/// Where the map's basemap is saved
const BASEMAP_KEY: &str = "basemap";
/// Where the choice to show the sticks over the map is saved
const STICKS_KEY: &str = "sticks";
/// Where the theme is saved
const THEME_KEY: &str = "theme";
/// Where the layouts are saved
const LAYOUTS_KEY: &str = "layouts";

pub struct ViewerApp {
    pub session: Session,
    pub layouts: Layouts,
    /// The open layout's tab, and the panels' open tabs, drawn this frame: joined once the
    /// frame is drawn
    pub layout_tab: Option<egui::Rect>,
    pub panel_tabs: Vec<egui::Rect>,
    pub map: MapView,
    pub charts: ChartsView,
    pub toasts: Vec<Toast>,
    /// What runs now, shown in the top bar
    pub activity: Option<String>,
    pub key: KeyState,
    pub settings: Settings,
    /// Chosen in the settings, kept between launches
    pub units: Units,
    pub theme: theme::Choice,
    /// The backend itself, to give it the key: the session only knows the trait
    backend: Arc<MemoryBackend>,
    /// A log was opened and waits for its keys: it opens once they are fetched
    waiting: bool,
    jobs: Jobs<Done>,
    /// Where to put the playhead once the flight is open
    open_at: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    screenshot: Option<Screenshot>,
}

impl ViewerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let choice: theme::Choice = cc
            .storage
            .and_then(|storage| eframe::get_value(storage, THEME_KEY))
            .unwrap_or_default();
        theme::apply(&cc.egui_ctx, choice);
        // The vector map draws with wgpu, which eframe always uses here
        walkers::install_renderer(cc.wgpu_render_state.as_ref());
        // The page has one thread: the backend is shared without being Send there
        #[cfg_attr(
            target_arch = "wasm32",
            expect(clippy::arc_with_non_send_sync, reason = "one thread on the web")
        )]
        let backend = Arc::new(MemoryBackend::new(NoKeychains));
        let mut app = ViewerApp {
            session: Session::new(backend.clone()),
            layouts: cc
                .storage
                .and_then(|storage| eframe::get_value::<Layouts>(storage, LAYOUTS_KEY))
                .map(Layouts::loaded)
                .unwrap_or_default(),
            layout_tab: None,
            panel_tabs: Vec::new(),
            map: {
                let mut map = MapView::new(&cc.egui_ctx);
                if let Some(basemap) = cc
                    .storage
                    .and_then(|storage| eframe::get_value(storage, BASEMAP_KEY))
                {
                    map.basemap = basemap;
                }
                if let Some(sticks) = cc
                    .storage
                    .and_then(|storage| eframe::get_value(storage, STICKS_KEY))
                {
                    map.sticks = sticks;
                }
                map
            },
            charts: ChartsView::default(),
            toasts: Vec::new(),
            activity: None,
            key: KeyState::Loading,
            settings: Settings::default(),
            units: cc
                .storage
                .and_then(|storage| eframe::get_value(storage, UNITS_KEY))
                .unwrap_or_default(),
            theme: choice,
            backend,
            waiting: false,
            jobs: Jobs::new(&cc.egui_ctx),
            open_at: None,
            #[cfg(not(target_arch = "wasm32"))]
            screenshot: None,
        };
        #[cfg(not(target_arch = "wasm32"))]
        app.launch_options();
        #[cfg(not(target_arch = "wasm32"))]
        if app.screenshot.is_some() {
            app.jobs
                .spawn(async { Done::KeyLoaded(key::load_from_environment().await) });
            return app;
        }
        app.jobs.spawn(async { Done::KeyLoaded(key::load().await) });
        app
    }

    /// Opens the settings
    pub fn open_settings(&mut self) {
        self.settings.open = true;
    }

    /// What the settings window asked for
    pub fn settings_action(&mut self, action: Action) {
        match action {
            Action::Save(value) => self
                .jobs
                .spawn(async move { Done::KeySaved(key::save(value).await) }),
            Action::Remove => self
                .jobs
                .spawn(async { Done::KeyRemoved(key::remove().await) }),
            Action::ResetLayouts => {
                self.layouts = Layouts::default();
                self.toast("The default layouts are back.".into(), Tone::Neutral);
            }
        }
    }

    /// Gives the key to the backend, then imports the flights that waited for it
    fn use_key(&mut self, key: Key) {
        self.key = KeyState::Set(key.stored);
        let api = DjiApi::new(key.value);
        // The DJI API refuses browsers (no CORS headers): the page asks its own server, which
        // forwards. `trunk serve` does it with the proxy of Trunk.toml.
        #[cfg(target_arch = "wasm32")]
        let api = api.with_endpoint(WEB_KEYCHAINS_ENDPOINT);
        self.backend.set_keychains(api);
        if self.waiting {
            self.activity = Some("Fetching the keys of the log".into());
            self.dispatch(Call::new("flight_reimport", json!({ "which": "pending" })));
        }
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
        if let Some(units) = var_os("VIEWER_UNITS").and_then(|u| Units::from_name(u.to_str()?)) {
            self.units = units;
        }
        if let Some(basemap) = var_os("VIEWER_BASEMAP")
            .and_then(|b| crate::panels::map::Basemap::from_name(b.to_str()?))
        {
            self.map.basemap = basemap;
        }
        // Layouts by template name, `empty` for an empty one, the last one open
        if let Some(names) = var_os("VIEWER_LAYOUTS").and_then(|n| n.into_string().ok()) {
            let templates: Vec<_> = names
                .split(',')
                .map(|name| {
                    Template::ALL
                        .into_iter()
                        .find(|t| t.title().eq_ignore_ascii_case(name))
                })
                .collect();
            self.layouts = Layouts::of(&templates);
        }
        // The group of a panel shown alone, in the open layout
        if let Some(pane) = var_os("VIEWER_MAXIMIZE").and_then(|p| p.into_string().ok()) {
            let layout = self.layouts.active_mut();
            // Each panel in its group of tabs, as once drawn
            layout.tree.simplify(&egui_tiles::SimplificationOptions {
                all_panes_must_have_tabs: true,
                ..Default::default()
            });
            let pane = crate::panels::Pane::from(pane);
            if let Some(group) = layout
                .tree
                .tiles
                .find_pane(&pane)
                .and_then(|tile| layout.tree.tiles.parent_of(tile))
            {
                crate::panels::maximize(&mut layout.tree, group);
                layout.maximized = Some(group);
            }
        }
        if let Some(choice) =
            var_os("VIEWER_THEME").and_then(|t| theme::Choice::from_name(t.to_str()?))
        {
            self.theme = choice;
        }
        self.screenshot = var_os("VIEWER_SCREENSHOT").map(|path| Screenshot {
            path: path.into(),
            settled_since: None,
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
            Ok(Done::KeyLoaded(loaded)) => match loaded {
                Ok(Some(key)) => self.use_key(key),
                Ok(None) => self.key = KeyState::Missing,
                Err(error) => self.key = KeyState::Failed(error),
            },
            Ok(Done::KeySaved(saved)) => match saved {
                Ok(key) => {
                    self.toast(format!("The key is kept in {}.", key.stored), Tone::Neutral);
                    self.settings.open = false;
                    self.settings.note = None;
                    self.use_key(key);
                }
                Err(error) => self.toast(error, Tone::Error),
            },
            Ok(Done::KeyRemoved(removed)) => match removed {
                Ok(()) => {
                    self.backend.set_keychains(NoKeychains);
                    self.key = KeyState::Missing;
                }
                Err(error) => self.toast(error, Tone::Error),
            },
        }
    }

    fn finished(&mut self, id: &str, result: Result<serde_json::Value, CommandError>) {
        match (id, &result) {
            ("flight_open" | "flight_select", Ok(_)) => {
                self.activity = None;
                self.waiting = false;
                if let Some(t) = self.open_at.take() {
                    self.dispatch(Call::new("playback_seek", json!({ "t": t })));
                }
            }
            // A log waiting for its keys: the settings say why, and take the key
            ("flight_open", Err(error)) if error.code == ErrorCode::Pending => {
                self.activity = None;
                self.waiting = true;
                // The window is the fix: its cause only
                self.settings.note = Some(error.message.clone());
                self.settings.open = true;
                return;
            }
            ("flight_reimport", Ok(reimported)) => {
                self.activity = None;
                let done = reimported["done"].as_array().and_then(|done| done.last());
                match done {
                    Some(flight) if self.waiting => {
                        self.dispatch(Call::new("flight_select", json!({ "flight": flight })));
                    }
                    // Still waiting: the settings say why, from the DJI answer
                    _ if self.waiting => {
                        let reason = reimported["pending"][0]["reason"].as_str();
                        self.settings.note = Some(
                            reason
                                .unwrap_or("The keys of the log could not be fetched.")
                                .to_owned(),
                        );
                        self.settings.open = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if let Err(error) = result {
            self.activity = None;
            self.toast(error.for_people(), Tone::Error);
        }
    }

    pub fn toast(&mut self, message: String, tone: Tone) {
        self.toasts.push(Toast {
            message,
            tone,
            // Set on the next frame, which knows the time
            until: f64::NAN,
            undo: None,
        });
    }

    /// A layout was removed: a toast offers to put it back
    pub fn removed(&mut self, removed: Removed) {
        self.toasts.push(Toast {
            message: format!("The layout {} was deleted.", removed.name()),
            tone: Tone::Neutral,
            until: f64::NAN,
            undo: Some(removed),
        });
    }

    /// The Undo of a toast
    pub fn undo(&mut self, index: usize) {
        let toast = self.toasts.remove(index);
        if let Some(removed) = toast.undo {
            self.layouts.restore(removed);
        }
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
        let new = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::T);
        if self.session.flight().is_some() && ctx.input_mut(|i| i.consume_shortcut(&new)) {
            self.layouts.add(None);
        }
        // ⌘1 to ⌘9 open a layout
        const DIGITS: [egui::Key; 9] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        for (index, key) in DIGITS.into_iter().enumerate() {
            let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key);
            if ctx.input_mut(|i| i.consume_shortcut(&shortcut)) {
                self.layouts.open(index);
            }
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
        // The arrows step through the events, and with Shift through the flight modes
        if typing || self.session.flight().is_none() {
            return;
        }
        for (key, direction) in [
            (egui::Key::ArrowLeft, "previous"),
            (egui::Key::ArrowRight, "next"),
        ] {
            let params = json!({ "direction": direction });
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.dispatch(Call::new("playback_step_event", params));
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, key)) {
                self.dispatch(Call::new("playback_step_flight_mode", params));
            }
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
        // Waits until the jobs end and the map's tiles are drawn, then for the layout and the
        // animations to settle
        let now = ctx.input(|i| i.time);
        if self.jobs.is_busy() || self.map.is_loading() {
            screenshot.settled_since = None;
            return;
        }
        let since = *screenshot.settled_since.get_or_insert(now);
        if now - since < 0.6 {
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
    /// When the jobs ended: animations (a modal fading in) take a moment after
    settled_since: Option<f64>,
    taken: bool,
}

impl eframe::App for ViewerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The choice of the settings, then the palette of the theme egui resolved from it and
        // from the system, for everything drawn in this frame
        if ctx.options(|o| o.theme_preference) != self.theme.into() {
            ctx.set_theme(self.theme);
        }
        theme::follow(ctx);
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

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.screenshot.is_some() {
            return;
        }
        eframe::set_value(storage, UNITS_KEY, &self.units);
        eframe::set_value(storage, BASEMAP_KEY, &self.map.basemap);
        eframe::set_value(storage, STICKS_KEY, &self.map.sticks);
        eframe::set_value(storage, THEME_KEY, &self.theme);
        eframe::set_value(storage, LAYOUTS_KEY, &self.layouts);
    }

    /// Only what the app saves itself: egui's memory holds the zoom of charts of past flights
    fn persist_egui_memory(&self) -> bool {
        false
    }
}
