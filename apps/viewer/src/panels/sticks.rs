//! The sticks of the remote controller at the playhead, over the bottom of the map: the left
//! one (yaw, throttle) and the right one (roll, pitch), as in the usual mode 2

use egui::{vec2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, Ui, UiBuilder};
use flight_model::{Channel, FlightLog, Stick};

use crate::theme;

/// The side of the square of a stick, in points
const SIZE: f32 = 56.0;
/// The radius of the head of a stick
const HEAD: f32 = 5.0;

/// Room around the sticks inside their frame, and between them
const MARGIN: i8 = 8;
const GAP: f32 = 10.0;

/// Draws both sticks centered at the bottom of `map`, when the flight has them. A stick the log
/// leaves out stays in the middle.
pub fn overlay(ui: &mut Ui, map: Rect, flight: &FlightLog, t: f64) {
    let sticks = [Stick::Yaw, Stick::Throttle, Stick::Roll, Stick::Pitch];
    if !sticks.iter().any(|&s| {
        flight
            .series(Channel::Stick(s))
            .is_some_and(|s| s.has_values())
    }) {
        return;
    }
    let [yaw, throttle, roll, pitch] = sticks.map(|stick| {
        flight
            .value_at(Channel::Stick(stick), t)
            .filter(|v| !v.is_nan())
            .map_or(0.0, |v| v.clamp(-1.0, 1.0) as f32)
    });
    let margin = f32::from(MARGIN);
    let size = vec2(2.0 * SIZE + GAP + 2.0 * margin, SIZE + 2.0 * margin);
    let area = map.shrink(10.0);
    let rect = Rect::from_min_size(
        Pos2::new(area.center().x - size.x / 2.0, area.bottom() - size.y),
        size,
    );
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        // See-through, so that the map shows around the sticks
        Frame::new()
            .fill(theme::panel().gamma_multiply(0.55))
            .stroke(Stroke::new(1.0, theme::line()))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(MARGIN))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    stick(ui, yaw, throttle, "Left stick: yaw and throttle");
                    stick(ui, roll, pitch, "Right stick: roll and pitch");
                });
            });
    });
}

/// One stick: its gate, rings at half and full travel, a cross through the middle, and the
/// head where it is, `x` to the right and `y` up from -1 to 1
fn stick(ui: &mut Ui, x: f32, y: f32, name: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
    response.on_hover_text(name);
    let painter = ui.painter();
    let center = rect.center();
    let radius = SIZE / 2.0;
    let faint = Stroke::new(1.0, theme::line());

    // The gate: a dark well with a soft edge
    painter.circle(center, radius, theme::sunken().gamma_multiply(0.45), faint);
    painter.circle_stroke(
        center,
        radius / 2.0,
        Stroke::new(1.0, theme::line().gamma_multiply(0.6)),
    );
    let arm = radius - 6.0;
    painter.line_segment([center - vec2(arm, 0.0), center + vec2(arm, 0.0)], faint);
    painter.line_segment([center - vec2(0.0, arm), center + vec2(0.0, arm)], faint);

    // The head, kept in the gate: full travel on both axes reaches its edge
    let reach = radius - HEAD - 3.0;
    let mut offset = vec2(x, -y);
    if offset.length() > 1.0 {
        offset = offset.normalized();
    }
    let head = center + offset * reach;
    let moved = offset.length() > 0.02;
    if moved {
        painter.line_segment(
            [center, head],
            Stroke::new(2.5, theme::ACCENT.gamma_multiply(0.85)),
        );
    }
    painter.circle_filled(
        center,
        2.0,
        if moved { theme::ACCENT } else { theme::ink_3() },
    );
    painter.circle_filled(
        head + vec2(0.0, 1.0),
        HEAD + 1.5,
        Color32::from_black_alpha(140),
    );
    painter.circle(head, HEAD, theme::ink(), Stroke::new(1.5, theme::ACCENT));
}
