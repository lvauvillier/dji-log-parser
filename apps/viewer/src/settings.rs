//! The settings window: the theme, the units and the DJI API key

use egui::{CornerRadius, Frame, Margin, Stroke, Ui};

use crate::key::{self, Stored};
use crate::theme;
use crate::ui::widgets::{self, Kind};
use crate::units::Units;

/// Where the key stands
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyState {
    Loading,
    Missing,
    Set(Stored),
    Failed(String),
}

#[derive(Default)]
pub struct Settings {
    pub open: bool,
    /// The key being typed
    pub draft: String,
    /// Why the window opened: a log waiting for its keys
    pub note: Option<String>,
}

/// What the user asked for
pub enum Action {
    Save(String),
    Remove,
    /// Back to the layouts of the first launch
    ResetLayouts,
}

const DEVELOPER: &str = "https://developer.dji.com/user";

pub fn ui(
    settings: &mut Settings,
    key: &KeyState,
    units: &mut Units,
    choice: &mut theme::Choice,
    busy: bool,
    ctx: &egui::Context,
) -> Option<Action> {
    if !settings.open {
        return None;
    }
    let mut action = None;
    let frame = Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::line()))
        .corner_radius(CornerRadius::same(theme::PANEL_RADIUS))
        .shadow(theme::shadow())
        .inner_margin(Margin::same(20));
    let response = egui::Modal::new(egui::Id::unique("settings"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                egui::RichText::new("Settings")
                    .font(theme::semibold(16.0))
                    .color(theme::ink()),
            );
            ui.add_space(16.0);
            widgets::section_label(ui, "Theme");
            ui.add_space(6.0);
            let labels = theme::Choice::ALL.map(theme::Choice::label);
            let selected = theme::Choice::ALL
                .iter()
                .position(|c| c == choice)
                .unwrap_or(0);
            if let Some(index) = widgets::segmented(ui, &labels, selected) {
                *choice = theme::Choice::ALL[index];
            }
            ui.add_space(20.0);
            widgets::section_label(ui, "Units");
            ui.add_space(6.0);
            let labels = Units::ALL.map(Units::label);
            let selected = Units::ALL.iter().position(|u| u == units).unwrap_or(0);
            if let Some(index) = widgets::segmented(ui, &labels, selected) {
                *units = Units::ALL[index];
            }
            ui.add_space(20.0);
            widgets::section_label(ui, "Layouts");
            ui.add_space(6.0);
            if widgets::button(ui, Kind::Secondary, None, "Restore the default layouts").clicked() {
                action = Some(Action::ResetLayouts);
            }
            ui.add_space(20.0);
            widgets::section_label(ui, "DJI API key");
            ui.add_space(8.0);
            if let Some(note) = &settings.note {
                notice(ui, note);
                ui.add_space(8.0);
            }
            ui.label(
                egui::RichText::new(
                    "Logs of version 13 and later, written by the recent DJI apps, are encrypted. \
                     Their keys come from DJI, fetched with an API key that DJI gives for free: \
                     create an app of type Open API on DJI Developer, then copy its App Key.",
                )
                .color(theme::ink_2()),
            );
            ui.hyperlink_to(
                egui::RichText::new("Open DJI Developer").color(theme::ACCENT),
                DEVELOPER,
            );
            ui.add_space(12.0);

            let input = ui.add(
                egui::TextEdit::singleline(&mut settings.draft)
                    .password(true)
                    .hint_text("App Key")
                    .font(theme::mono(13.0))
                    .margin(Margin::symmetric(10, 7))
                    .desired_width(f32::INFINITY),
            );
            let typed = key::clean(&settings.draft);
            let submitted = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            status(ui, key);
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.add_enabled_ui(typed.is_some() && !busy, |ui| {
                    if widgets::button(ui, Kind::Primary, None, "Save the key").clicked()
                        || submitted
                    {
                        action = typed.clone().map(Action::Save);
                    }
                });
                let removable = matches!(key, KeyState::Set(Stored::Keychain | Stored::Browser));
                if removable && widgets::button(ui, Kind::Quiet, None, "Remove the key").clicked() {
                    action = Some(Action::Remove);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, Kind::Secondary, None, "Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "The key is personal: it stays on this device and goes to DJI only.",
                )
                .font(theme::body(12.0))
                .color(theme::ink_3()),
            );
        });
    if response.should_close() {
        settings.open = false;
        settings.note = None;
    }
    if action.is_some() {
        settings.draft.clear();
    }
    action
}

fn status(ui: &mut Ui, key: &KeyState) {
    let (text, color) = match key {
        KeyState::Loading => ("Reading the key…".to_owned(), theme::ink_3()),
        KeyState::Missing => ("No key is set.".to_owned(), theme::ink_3()),
        KeyState::Set(stored) => (format!("A key is set, kept in {stored}."), theme::success()),
        KeyState::Failed(error) => (
            format!("The key could not be read: {error}."),
            theme::error(),
        ),
    };
    ui.label(
        egui::RichText::new(text)
            .font(theme::body(12.0))
            .color(color),
    );
}

fn notice(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(theme::warning().gamma_multiply(0.12))
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(text).color(theme::warning()));
        });
}
