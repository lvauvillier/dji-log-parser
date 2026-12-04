//! The charts: one strip per quantity, stacked, sharing the time axis and the cursor. A click
//! moves the playhead; the wheel and a drag zoom and pan the time, a double click shows it all.

use std::sync::Arc;

use egui::{Id, Stroke, Ui};
use egui_plot::{AxisHints, Line, Plot, PlotPoints, Points};
use flight_commands::{Call, Session};
use flight_model::{BatteryChannel, BatteryId, Channel, FlightLog};
use serde_json::json;

use super::pyramid::Pyramid;
use crate::shell::clock;
use crate::theme;
use crate::ui::widgets;

/// The strips, top to bottom, with the channels each draws
const STRIPS: [Strip; 4] = [
    Strip {
        title: "Height",
        channels: &[Channel::HeightAboveTakeoff],
        precision: 1,
    },
    Strip {
        title: "Speed",
        channels: &[Channel::HorizontalSpeed, Channel::VerticalSpeed],
        precision: 1,
    },
    Strip {
        title: "Battery",
        channels: &[Channel::Battery(
            BatteryId::Total,
            BatteryChannel::ChargeLevel,
        )],
        precision: 0,
    },
    Strip {
        title: "Distance to home",
        channels: &[Channel::DistanceToHome],
        precision: 0,
    },
];

/// The height of a strip's title row
const TITLE_HEIGHT: f32 = 18.0;
/// Points drawn per point of width at most: more adds nothing visible
const POINTS_PER_PIXEL: f32 = 2.0;

struct Strip {
    title: &'static str,
    channels: &'static [Channel],
    precision: usize,
}

/// The charts' state between frames
#[derive(Default)]
pub struct ChartsView {
    flight: Option<Arc<FlightLog>>,
    /// The levels of each drawn channel
    pyramids: Vec<(Channel, Pyramid)>,
    /// The time under the pointer, on any strip: every strip shows its values there
    hover: Option<f64>,
    /// The pointer is close enough to the playhead to grab it
    near_playhead: bool,
    /// The playhead is being dragged
    scrubbing: bool,
}

/// How close to the playhead, in points, the pointer grabs it
const GRAB_DISTANCE: f32 = 5.0;

impl ChartsView {
    fn pyramid(&self, channel: Channel) -> Option<&Pyramid> {
        self.pyramids
            .iter()
            .find(|(c, _)| *c == channel)
            .map(|(_, p)| p)
    }
}

pub fn ui(ui: &mut Ui, view: &mut ChartsView, session: &Session, calls: &mut Vec<Call>) {
    let Some(flight) = session.flight() else {
        return;
    };
    if !view.flight.as_ref().is_some_and(|f| Arc::ptr_eq(f, flight)) {
        view.pyramids = STRIPS
            .iter()
            .flat_map(|strip| strip.channels)
            .filter_map(|&channel| {
                let series = flight.series(channel).filter(|s| s.has_values())?;
                Some((channel, Pyramid::new(&flight.timeline, series)))
            })
            .collect();
        view.flight = Some(flight.clone());
    }
    let strips: Vec<&Strip> = STRIPS
        .iter()
        .filter(|strip| strip.channels.iter().any(|&c| view.pyramid(c).is_some()))
        .collect();
    if strips.is_empty() {
        widgets::placeholder(
            ui,
            crate::ui::icons::Icon::Chart,
            "Charts",
            "This log has nothing to chart",
        );
        return;
    }

    let start = flight.timeline.t.first().copied().unwrap_or(0.0);
    let end = flight.timeline.t.last().copied().unwrap_or(start);
    let playhead = session.playhead();
    // One group per flight, so that a new flight starts unzoomed
    let group = Id::unique(("charts", Arc::as_ptr(flight)));
    // Sizes are worked out here: no spacing is added between the rows
    ui.spacing_mut().item_spacing.y = 0.0;
    // The time axis under the last strip, with room below its labels
    let axis_height = 30.0;
    let spacing = 8.0;
    let room = ui.available_height() - axis_height - spacing * (strips.len() - 1) as f32;
    let strip_height = (room / strips.len() as f32).max(TITLE_HEIGHT + 40.0);
    let width = ui.available_width();

    let mut seek = None;
    let mut transform = None;
    // The vertical lines are known once the strips are drawn, but go under the curves and the
    // titles: their place is kept here, before them
    let lines = ui.painter().add(egui::Shape::Noop);
    // The plotted areas, top to bottom: the lines and the pointer span all of them
    let mut frames: Option<egui::Rect> = None;
    // The strips with their titles, where the pointer counts
    let mut area: Option<egui::Rect> = None;
    // The values the titles and the dots show: under the pointer, else at the playhead
    let hover = view.hover.filter(|_| !view.scrubbing);
    let grab = view.near_playhead || view.scrubbing;
    for (index, strip) in strips.iter().enumerate() {
        let last = index + 1 == strips.len();
        // Each strip gets an exact share, so that the last one keeps its time axis in view
        let size = egui::vec2(width, strip_height + if last { axis_height } else { 0.0 });
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        area = Some(area.map_or(rect, |a| a.union(rect)));
        let mut strip_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        title(
            &mut strip_ui,
            strip,
            flight,
            hover.unwrap_or(playhead),
            hover,
            start,
        );
        let plot = Plot::new(("chart", strip.title, Arc::as_ptr(flight)))
            .height(strip_ui.available_height())
            .link_axis(group, [true, false])
            .default_x_bounds(start, end)
            .auto_bounds([false, true])
            .allow_zoom([true, false])
            .allow_scroll([true, false])
            // Grabbing the playhead drags it rather than the time
            .allow_drag([!grab, false])
            .allow_boxed_zoom(false)
            .show_axes([last, true])
            .show_background(false)
            .show_crosshair(false)
            .grid_color(theme::LINE)
            .grid_spacing(egui::Rangef::new(14.0, 120.0))
            .custom_x_axes(vec![
                axis(AxisHints::new_x()).formatter(move |mark, _| clock(mark.value - start))
            ])
            .custom_y_axes(vec![axis(AxisHints::new_y())
                .label_spacing(egui::Rangef::new(14.0, 20.0))
                .min_thickness(36.0)])
            .label_formatter(|_| None);
        let response = plot.show(&mut strip_ui, |plot_ui| {
            let bounds = plot_ui.plot_bounds();
            let (from, to) = (bounds.min()[0], bounds.max()[0]);
            let width = plot_ui.response().rect.width();
            let max = (width * POINTS_PER_PIXEL).max(64.0) as usize;
            for &channel in strip.channels {
                let Some(pyramid) = view.pyramid(channel) else {
                    continue;
                };
                let color = theme::channel_color(channel);
                for (part, points) in runs(pyramid.visible(from, to, max)).enumerate() {
                    plot_ui.line(
                        Line::new(channel.label(), PlotPoints::new(points))
                            .id(("line", channel.id(), part))
                            .color(color)
                            .width(1.5)
                            .allow_hover(false),
                    );
                }
            }
            if let Some(t) = hover {
                for &channel in strip.channels {
                    let Some(value) = flight.value_at(channel, t).filter(|v| v.is_finite()) else {
                        continue;
                    };
                    plot_ui.points(
                        Points::new(channel.label(), vec![[t, value]])
                            .id(("hover", channel.id()))
                            .color(theme::channel_color(channel))
                            .radius(3.5)
                            .allow_hover(false),
                    );
                }
            }
        });
        if response.response.clicked() {
            if let Some(at) = response.response.interact_pointer_pos() {
                seek = Some(response.transform.value_from_position(at).x);
            }
        }
        let frame = *response.transform.frame();
        frames = Some(frames.map_or(frame, |f| f.union(frame)));
        transform = Some(response.transform);
        if !last {
            ui.add_space(spacing);
        }
    }

    let (Some(transform), Some(frames), Some(area)) = (transform, frames, area) else {
        return;
    };
    // The pointer counts anywhere over the charts, titles and gaps included, at the time under it
    let pointer = ui
        .ctx()
        .pointer_hover_pos()
        .filter(|p| frames.x_range().contains(p.x) && ui.rect_contains_pointer(area));
    let playhead_x = transform.position_from_point_x(playhead);
    let near_playhead = pointer.is_some_and(|p| (p.x - playhead_x).abs() <= GRAB_DISTANCE);
    let hovered = pointer.map(|p| transform.value_from_position(p).x);

    // A press on the playhead drags it, on every strip, until the button is released
    if view.near_playhead && near_playhead && ui.input(|i| i.pointer.primary_pressed()) {
        view.scrubbing = true;
    }
    if view.scrubbing {
        let (down, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
        match (down, at) {
            (true, Some(at)) => seek = Some(transform.value_from_position(at).x),
            _ => view.scrubbing = false,
        }
    }

    // One line for the playhead and one for the pointer, through all the strips
    let line = |x: f32, stroke: Stroke| {
        frames
            .x_range()
            .contains(x)
            .then(|| egui::Shape::vline(x, frames.y_range(), stroke))
    };
    let width = if grab || near_playhead { 2.0 } else { 1.0 };
    let shapes: Vec<egui::Shape> = [
        pointer
            .filter(|_| !view.scrubbing)
            .and_then(|p| line(p.x, Stroke::new(1.0, theme::INK_4))),
        line(playhead_x, Stroke::new(width, theme::INK)),
    ]
    .into_iter()
    .flatten()
    .collect();
    ui.painter().set(lines, egui::Shape::Vec(shapes));

    if view.scrubbing || near_playhead {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    // Shown one frame late, as the strips above the pointer are drawn before it is known
    if hovered != view.hover || near_playhead != view.near_playhead {
        ui.ctx().request_repaint();
    }
    view.hover = hovered;
    view.near_playhead = near_playhead;

    if let Some(t) = seek {
        calls.push(Call::new(
            "playback_seek",
            json!({ "t": t.clamp(start, end) }),
        ));
    }
}

/// The title of a strip, with the value of each channel in its color at a time: the hovered one,
/// shown after them, else the playhead
fn title(ui: &mut Ui, strip: &Strip, flight: &FlightLog, t: f64, hover: Option<f64>, start: f64) {
    ui.horizontal(|ui| {
        ui.set_height(TITLE_HEIGHT);
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(widgets::caps(strip.title, theme::mono(11.0), theme::INK_3));
        for &channel in strip.channels {
            if !flight.series(channel).is_some_and(|s| s.has_values()) {
                continue;
            }
            let value = flight
                .value_at(channel, t)
                .filter(|v| v.is_finite())
                .map_or_else(|| "—".to_owned(), |v| widgets::number(v, strip.precision));
            let unit = channel.info().quantity.unit();
            let color = theme::channel_color(channel);
            let text = if strip.channels.len() > 1 {
                format!("{} {value} {unit}", short_label(channel))
            } else {
                format!("{value} {unit}")
            };
            ui.label(
                egui::RichText::new(text)
                    .font(theme::mono(11.0))
                    .color(color),
            );
        }
        if let Some(t) = hover {
            ui.label(
                egui::RichText::new(format!("at {}", clock(t - start)))
                    .font(theme::mono(11.0))
                    .color(theme::INK_4),
            );
        }
    });
}

/// Tick labels small and quiet, in the mono font of the values
fn axis(hints: AxisHints<'_>) -> AxisHints<'_> {
    hints
        .tick_label_font(theme::mono(10.0))
        .tick_label_color(theme::INK_3)
}

/// How a channel is named next to another in a strip
fn short_label(channel: Channel) -> &'static str {
    match channel {
        Channel::HorizontalSpeed => "H",
        Channel::VerticalSpeed => "V",
        _ => "",
    }
}

/// The runs of known values, so that the line breaks where values are missing
fn runs(points: &[[f64; 2]]) -> impl Iterator<Item = Vec<[f64; 2]>> + '_ {
    points
        .split(|p| p[1].is_nan())
        .filter(|run| !run.is_empty())
        .map(<[_]>::to_vec)
}
