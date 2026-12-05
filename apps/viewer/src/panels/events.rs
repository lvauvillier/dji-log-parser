//! The events of the flight: a click moves the playhead to the event

use egui::{Align2, CornerRadius, Sense, Ui, Vec2};
use flight_commands::Call;
use flight_model::{Event, EventKind, FlightLog, Severity};
use serde_json::json;

use crate::theme;

const ROW_HEIGHT: f32 = 22.0;

pub fn ui(ui: &mut Ui, flight: &FlightLog, playhead: f64, calls: &mut Vec<Call>) {
    let start = flight.timeline.t.first().copied().unwrap_or(0.0);
    // The last event at or before the playhead
    let current = flight
        .events
        .partition_point(|e| e.t <= playhead)
        .checked_sub(1);
    ui.spacing_mut().item_spacing.y = 2.0;
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        ROW_HEIGHT,
        flight.events.len(),
        |ui, rows| {
            for index in rows {
                let event = &flight.events[index];
                if row(ui, event, event.t - start, current == Some(index)) {
                    calls.push(Call::new("playback_seek", json!({ "t": event.t })));
                }
            }
        },
    );
}

/// One event; true when clicked
fn row(ui: &mut Ui, event: &Event, since_start: f64, current: bool) -> bool {
    let size = Vec2::new(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let text = event.message.as_deref().unwrap_or(kind_label(event.kind));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::CONTROL_RADIUS);
    if current {
        painter.rect_filled(rect, radius, theme::wash_selected());
    }
    if response.hovered() {
        painter.rect_filled(rect, radius, theme::wash());
    }
    let color = match event.severity {
        Severity::Info => theme::ink_3(),
        Severity::Caution => theme::ink_2(),
        Severity::Warning => theme::warning(),
        Severity::Critical => theme::error(),
    };
    let y = rect.center().y;
    painter.circle_filled(egui::pos2(rect.left() + 7.0, y), 2.5, color);
    painter.text(
        egui::pos2(rect.left() + 16.0, y),
        Align2::LEFT_CENTER,
        crate::shell::clock(since_start),
        theme::mono(12.0),
        theme::ink_3(),
    );
    let text_rect = rect
        .with_min_x(rect.left() + 62.0)
        .shrink2(Vec2::new(0.0, 2.0));
    // One line, cut with an ellipsis: the whole text is in the tooltip
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), theme::body(13.0), theme::ink());
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_rect.width());
    let galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(text_rect.left(), y - galley.size().y / 2.0),
        galley,
        theme::ink(),
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(text)
        .clicked()
}

/// The name of an event without its own message
pub fn kind_label(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Tip => "Tip",
        EventKind::Warning => "Warning",
        EventKind::Photo => "Photo",
        EventKind::VideoStart => "Video started",
        EventKind::VideoStop => "Video stopped",
        EventKind::Takeoff => "Takeoff",
        EventKind::Landing => "Landing",
        EventKind::LowBattery => "Low battery",
        EventKind::CriticalBattery => "Critical battery",
    }
}
