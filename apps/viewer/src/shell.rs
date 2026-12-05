//! The frame of the app: the top bar, the inset content with the panels, the timeline at the
//! bottom, and what floats over them (the drop target, the toasts).

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Order, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use flight_commands::Call;
use flight_model::FlightLog;
use serde_json::json;

use crate::app::ViewerApp;
use crate::panels::{self, Edit, Panels};
use crate::theme;
use crate::ui::icons::{self, Icon};
use crate::ui::widgets::{self, Kind, Tone};

/// The radius of the playhead on the time bar
const KNOB_RADIUS: f32 = 6.0;

/// Playback speeds offered in the timeline
const SPEEDS: [(f64, &str); 6] = [
    (0.25, "0.25×"),
    (0.5, "0.5×"),
    (1.0, "1×"),
    (2.0, "2×"),
    (5.0, "5×"),
    (10.0, "10×"),
];

pub fn ui(app: &mut ViewerApp, ui: &mut Ui) {
    let chrome = Frame::new().fill(theme::chrome());
    // No margin below: the open layout's tab reaches down to the content's frame
    egui::Panel::top("top_bar")
        .frame(chrome.inner_margin(Margin {
            left: theme::PANEL_GAP,
            right: theme::PANEL_GAP,
            top: 6,
            bottom: 0,
        }))
        .show_separator_line(false)
        .show(ui, |ui| top_bar(app, ui));
    egui::Panel::bottom("timeline")
        .frame(chrome.inner_margin(Margin::symmetric(theme::PANEL_GAP, 8)))
        .show_separator_line(false)
        .show(ui, |ui| timeline(app, ui));
    egui::CentralPanel::no_frame()
        .frame(chrome.inner_margin(Margin::symmetric(theme::PANEL_GAP, 0)))
        .show(ui, |ui| {
            Frame::new()
                .fill(theme::bg())
                .stroke(Stroke::new(1.0, theme::line()))
                .corner_radius(CornerRadius::same(theme::PANEL_RADIUS))
                .inner_margin(0)
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if app.session.flight().is_some() {
                        layout(app, ui);
                    } else {
                        empty_state(app, ui);
                    }
                });
        });
    // Drawn after the frame: the open layout's tab joined to it
    if let Some(tab) = app.layout_tab {
        crate::layouts::join_to_frame(ui, tab, &app.panel_tabs);
    }
    let busy = app.is_busy();
    if let Some(action) = crate::settings::ui(
        &mut app.settings,
        &app.key,
        &mut app.units,
        &mut app.theme,
        busy,
        ui.ctx(),
    ) {
        app.settings_action(action);
    }
    drop_target(ui);
    toasts(app, ui);
}

/// The panels of the open layout, or the catalog when it has none
fn layout(app: &mut ViewerApp, ui: &mut Ui) {
    app.panel_tabs.clear();
    let others = app.layouts.others();
    let layout = app.layouts.active_mut();
    // The group shown alone was closed or moved: everything shows again
    if let Some(tile) = layout.maximized {
        if layout.tree.tiles.get(tile).is_none() {
            layout.maximized = None;
            panels::restore(&mut layout.tree);
        }
    }
    let maximized = layout.maximized;
    let tree = &mut layout.tree;
    let present = panels::panes(tree);
    if present.is_empty() {
        if let Some(pane) = panels::catalog_grid(ui) {
            panels::add_pane(tree, None, pane);
        }
        return;
    }
    let mut calls = Vec::new();
    let mut edits = Vec::new();
    let mut behavior = Panels {
        session: &app.session,
        map: &mut app.map,
        charts: &mut app.charts,
        units: app.units,
        calls: &mut calls,
        present,
        others,
        edits: &mut edits,
        maximized,
        open_tabs: Vec::new(),
    };
    let area = ui.max_rect();
    tree.ui(&mut behavior, ui);
    let open_tabs = std::mem::take(&mut behavior.open_tabs);
    // The frame's edge is around its line (1 point): the tiles touch it, with no margin
    round_corners(ui, area.expand(1.0));
    app.charts.end_frame(ui.ctx());
    app.panel_tabs = open_tabs;
    for edit in edits {
        match edit {
            Edit::Add { to, pane } => {
                panels::add_pane(&mut app.layouts.active_mut().tree, Some(to), pane)
            }
            Edit::Show(pane) => panels::show_pane(&mut app.layouts.active_mut().tree, pane),
            Edit::Move { tile, to } => app.layouts.move_pane(tile, to),
            Edit::Maximize(tile) => {
                let layout = app.layouts.active_mut();
                panels::maximize(&mut layout.tree, tile);
                layout.maximized = Some(tile);
            }
            Edit::Restore => {
                let layout = app.layouts.active_mut();
                panels::restore(&mut layout.tree);
                layout.maximized = None;
            }
        }
    }
    for call in calls {
        app.dispatch(call);
    }
}

/// The tiles are square: what they draw in the corners of the rounded frame is covered with the
/// color around it, and the frame's line drawn again there
fn round_corners(ui: &Ui, frame: Rect) {
    const STEPS: usize = 16;
    let r = f32::from(theme::PANEL_RADIUS);
    let painter = ui.painter();
    let corners = [
        (frame.left_top(), egui::vec2(r, r), 180.0_f32),
        (frame.right_top(), egui::vec2(-r, r), 270.0),
        (frame.right_bottom(), egui::vec2(-r, -r), 0.0),
        (frame.left_bottom(), egui::vec2(r, -r), 90.0),
    ];
    for (corner, offset, from) in corners {
        let center = corner + offset;
        let arc = |radius: f32| -> Vec<egui::Pos2> {
            (0..=STEPS)
                .map(|i| {
                    let angle = (from + 90.0 * i as f32 / STEPS as f32).to_radians();
                    center + radius * egui::vec2(angle.cos(), angle.sin())
                })
                .collect()
        };
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, theme::chrome());
        for point in arc(r) {
            mesh.colored_vertex(point, theme::chrome());
        }
        for i in 1..=STEPS as u32 {
            mesh.add_triangle(0, i, i + 1);
        }
        painter.add(mesh);
        // Opaque: drawn over the frame's own line where nothing covered it, a translucent one
        // would show twice as strong
        let line = theme::over(theme::line(), theme::bg());
        // A little along the straight edges at both ends, so that no pixel is left between
        // them and the arc
        let mut points = arc(r - 0.5);
        let tangent = |degrees: f32| {
            let angle = degrees.to_radians();
            egui::vec2(-angle.sin(), angle.cos())
        };
        let (first, last) = (points[0], points[STEPS]);
        points.insert(0, first - 1.5 * tangent(from));
        points.push(last + 1.5 * tangent(from + 90.0));
        painter.line(points, Stroke::new(1.0, line));
    }
}

fn top_bar(app: &mut ViewerApp, ui: &mut Ui) {
    let flight = app.session.flight().cloned();
    app.layout_tab = None;
    ui.horizontal(|ui| {
        ui.set_height(crate::layouts::TAB_HEIGHT);
        if widgets::icon_button(ui, Icon::Open, "Open a flight log (⌘O)").clicked() {
            app.pick();
        }
        // The layouts: the main navigation, first
        if flight.is_some() {
            ui.add_space(8.0);
            let bar = crate::layouts::bar(ui, &mut app.layouts);
            app.layout_tab = bar.open;
            if let Some(removed) = bar.removed {
                app.removed(removed);
            }
        }
        // What the content is about, on the right
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::Settings, "Settings").clicked() {
                app.open_settings();
            }
            if let Some(flight) = &flight {
                ui.add_space(8.0);
                if flight.summary.warnings > 0 {
                    let text = format!("{} warnings", flight.summary.warnings);
                    widgets::badge(ui, &text, Tone::Warning);
                }
                if let Some(start) = flight.summary.start {
                    ui.label(
                        egui::RichText::new(start.format("%Y-%m-%d %H:%M UTC").to_string())
                            .color(theme::ink_3()),
                    );
                }
                ui.label(
                    egui::RichText::new(title(flight))
                        .font(theme::semibold(14.0))
                        .color(theme::ink()),
                );
            }
            if let Some(activity) = &app.activity {
                ui.add_space(8.0);
                // A throttled indicator: egui's spinner would repaint every frame
                let time = ui.input(|i| i.time);
                let dots = ".".repeat((time * 3.0) as usize % 3 + 1);
                ui.label(
                    egui::RichText::new(format!("{activity}{dots:<3}"))
                        .font(theme::mono(12.0))
                        .color(theme::ink_3()),
                );
                ui.ctx().request_repaint_after_secs(1.0 / 3.0);
            }
        });
    });
}

/// The aircraft's name, else its model
fn title(flight: &FlightLog) -> String {
    let aircraft = &flight.meta.aircraft;
    aircraft
        .name
        .clone()
        .or_else(|| aircraft.model.clone())
        .unwrap_or_else(|| "Flight".to_owned())
}

fn empty_state(app: &mut ViewerApp, ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let center = rect.center();
    icons::paint(
        painter,
        Rect::from_center_size(center - Vec2::new(0.0, 70.0), Vec2::splat(48.0)),
        Icon::Aircraft,
        theme::ink_4(),
    );
    painter.text(
        center - Vec2::new(0.0, 20.0),
        Align2::CENTER_CENTER,
        "Open a flight log",
        theme::semibold(20.0),
        theme::ink(),
    );
    painter.text(
        center + Vec2::new(0.0, 8.0),
        Align2::CENTER_CENTER,
        "Drop a DJI flight record (.txt) here, or choose one.",
        theme::body(14.0),
        theme::ink_3(),
    );
    let button = Rect::from_center_size(
        center + Vec2::new(0.0, 52.0),
        Vec2::new(160.0, theme::CONTROL_HEIGHT),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(button)
            .layout(Layout::top_down(Align::Center)),
    );
    child.add_enabled_ui(!app.is_busy(), |ui| {
        if widgets::button(ui, Kind::Primary, Some(Icon::Open), "Choose a file").clicked() {
            app.pick();
        }
    });
}

fn timeline(app: &mut ViewerApp, ui: &mut Ui) {
    let flight = app.session.flight().cloned();
    let mut calls = Vec::new();
    ui.add_enabled_ui(flight.is_some(), |ui| {
        ui.horizontal(|ui| {
            ui.set_height(theme::CONTROL_HEIGHT);
            if widgets::icon_button(ui, Icon::Previous, "Previous event (←)").clicked() {
                calls.push(Call::new(
                    "playback_step_event",
                    json!({ "direction": "previous" }),
                ));
            }
            let (icon, tip, id) = if app.session.is_playing() {
                (Icon::Pause, "Pause (Space)", "playback_pause")
            } else {
                (Icon::Play, "Play (Space)", "playback_play")
            };
            if widgets::icon_button(ui, icon, tip).clicked() {
                calls.push(Call::new(id, json!({})));
            }
            if widgets::icon_button(ui, Icon::Next, "Next event (→)").clicked() {
                calls.push(Call::new(
                    "playback_step_event",
                    json!({ "direction": "next" }),
                ));
            }

            let (start, end) = flight
                .as_deref()
                .map_or((0.0, 0.0), |f| (first(f), last(f)));
            let clock = format!(
                "{} / {}",
                clock(app.session.playhead() - start),
                clock(end - start)
            );
            ui.label(
                egui::RichText::new(clock)
                    .font(theme::mono(13.0))
                    .color(theme::ink_2()),
            );
            ui.add_space(8.0);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let labels = SPEEDS.map(|(_, label)| label);
                let selected = SPEEDS
                    .iter()
                    .position(|(speed, _)| (speed - app.session.speed()).abs() < 1e-9)
                    .unwrap_or(2);
                if let Some(index) = widgets::dropdown(ui, "speed", &labels, selected) {
                    calls.push(Call::new(
                        "playback_set_speed",
                        json!({ "speed": SPEEDS[index].0 }),
                    ));
                }
                ui.add_space(8.0);
                if let Some(t) = scrubber(ui, flight.as_deref(), app.session.playhead()) {
                    calls.push(Call::new("playback_seek", json!({ "t": t })));
                }
            });
        });
    });
    for call in calls {
        app.dispatch(call);
    }
}

/// The time bar and the playhead. Returns the time clicked or dragged to.
fn scrubber(ui: &mut Ui, flight: Option<&FlightLog>, playhead: f64) -> Option<f64> {
    let size = Vec2::new(ui.available_width(), theme::CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, ui.is_enabled(), "Playhead"));
    // The playhead's knob stays inside the bar's room at both ends
    let bar = Rect::from_center_size(
        rect.center(),
        Vec2::new(rect.width() - 2.0 * KNOB_RADIUS, 8.0),
    );
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::CONTROL_RADIUS);
    painter.rect_filled(bar, radius, theme::sunken());
    let flight = flight?;
    let (start, end) = (first(flight), last(flight));
    if end <= start {
        return None;
    }
    let x = |t: f64| bar.left() + ((t - start) / (end - start)) as f32 * bar.width();

    let px = x(playhead);
    painter.rect_filled(
        Rect::from_x_y_ranges(bar.left()..=px, bar.y_range()),
        radius,
        theme::ACCENT,
    );
    painter.circle(
        egui::pos2(px, bar.center().y),
        KNOB_RADIUS,
        theme::ink(),
        Stroke::new(2.0, theme::chrome()),
    );

    // The time moves sideways, as on the charts
    let mut response = response.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    // Also while dragging, wherever the pointer goes: the time it is at
    let pointer = if response.dragged() {
        response.interact_pointer_pos()
    } else {
        response.hover_pos()
    };
    if let Some(pointer) = pointer {
        let x = pointer.x.clamp(bar.left(), bar.right());
        response = hover(ui, response, flight, bar, x, start, end);
    }
    if response.dragged() {
        // Kept while the drag goes beyond the bar
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if response.is_pointer_button_down_on() || response.clicked() {
        let pointer = response.interact_pointer_pos()?;
        let fraction = ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        return Some(start + f64::from(fraction) * (end - start));
    }
    None
}

/// Under the pointer: the event near it, else the time, with a mark on the bar
fn hover(
    ui: &Ui,
    response: egui::Response,
    flight: &FlightLog,
    bar: Rect,
    x: f32,
    start: f64,
    end: f64,
) -> egui::Response {
    let t_of =
        |x: f32| start + f64::from((x - bar.left()) / bar.width()).clamp(0.0, 1.0) * (end - start);
    let x_of = |t: f64| bar.left() + ((t - start) / (end - start)) as f32 * bar.width();
    ui.painter().line_segment(
        [
            egui::pos2(x, bar.top() - 3.0),
            egui::pos2(x, bar.bottom() + 3.0),
        ],
        Stroke::new(1.0, theme::ink_3()),
    );
    let near = flight
        .events
        .iter()
        .map(|e| (e, (x_of(e.t) - x).abs()))
        .filter(|(_, d)| *d <= EVENT_HOVER_DISTANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e);
    let t = near.map_or_else(|| t_of(x), |e| e.t);
    let time = clock(t - start);
    // At once and while the pointer moves, not after it rests as egui's tooltips do; centered
    // above the bar at the pointer
    let mut tooltip = egui::Tooltip::for_widget(&response);
    tooltip.popup = tooltip
        .popup
        .at_position(egui::pos2(x, bar.top() - 4.0))
        .align(egui::RectAlign::TOP)
        .align_alternatives(&[]);
    tooltip.show(|ui| {
        let mono = theme::mono(11.0);
        match near {
            Some(event) => {
                let text = event
                    .message
                    .as_deref()
                    .unwrap_or(crate::panels::event_label(event.kind));
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(time).font(mono).color(theme::ink_3()));
                    ui.label(egui::RichText::new(text).color(severity_color(event.severity)));
                });
            }
            None => {
                ui.label(egui::RichText::new(time).font(mono).color(theme::ink()));
            }
        }
    });
    response
}

/// How close to an event, in points, the pointer shows it
const EVENT_HOVER_DISTANCE: f32 = 5.0;

/// The color of an event, by how much it matters
fn severity_color(severity: flight_model::Severity) -> egui::Color32 {
    match severity {
        flight_model::Severity::Info => theme::ink_2(),
        flight_model::Severity::Caution => theme::ink(),
        flight_model::Severity::Warning => theme::warning(),
        flight_model::Severity::Critical => theme::error(),
    }
}

fn first(flight: &FlightLog) -> f64 {
    flight.timeline.t.first().copied().unwrap_or(0.0)
}

fn last(flight: &FlightLog) -> f64 {
    flight.timeline.t.last().copied().unwrap_or(0.0)
}

/// `m:ss`, or `h:mm:ss` past an hour
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// While files are dragged over the window
fn drop_target(ui: &Ui) {
    let ctx = ui.ctx();
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        Order::Foreground,
        egui::Id::unique("drop_target"),
    ));
    painter.rect_filled(screen, 0, Color32::from_black_alpha(170));
    painter.rect_stroke(
        screen.shrink(16.0),
        CornerRadius::same(theme::PANEL_RADIUS),
        Stroke::new(2.0, theme::ACCENT),
        StrokeKind::Inside,
    );
    painter.text(
        screen.center(),
        Align2::CENTER_CENTER,
        "Drop to open the flight",
        theme::body(20.0),
        theme::ink(),
    );
}

fn toasts(app: &mut ViewerApp, ui: &Ui) {
    if app.toasts.is_empty() {
        return;
    }
    let mut closed = None;
    let mut undone = None;
    egui::Area::new(egui::Id::unique("toasts"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -64.0))
        .order(Order::Foreground)
        .show(ui.ctx(), |ui| {
            for (index, toast) in app.toasts.iter().enumerate() {
                Frame::new()
                    .fill(theme::panel())
                    .stroke(Stroke::new(1.0, theme::line()))
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                    .shadow(theme::shadow())
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.horizontal(|ui| {
                            let color = match toast.tone {
                                Tone::Error => theme::error(),
                                Tone::Warning => theme::warning(),
                                Tone::Accent => theme::ACCENT,
                                Tone::Neutral => theme::ink_3(),
                            };
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, color);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&toast.message).color(theme::ink()),
                                )
                                .wrap(),
                            );
                            if toast.undo.is_some()
                                && widgets::button(ui, Kind::Quiet, None, "Undo").clicked()
                            {
                                undone = Some(index);
                            }
                            if widgets::icon_button(ui, Icon::Close, "Dismiss").clicked() {
                                closed = Some(index);
                            }
                        });
                    });
                ui.add_space(8.0);
            }
        });
    if let Some(index) = undone {
        app.undo(index);
    } else if let Some(index) = closed {
        app.toasts.remove(index);
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn clock_reads_minutes_then_hours() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(65.4), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-3.0), "0:00");
    }
}
