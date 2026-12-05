//! The charts, one per panel, which the user can tab, split and move. They share the time axis,
//! the pointer and the playhead: zooming one zooms them all, hovering one shows its time on all.
//! A click moves the playhead, a drag of the playhead line scrubs; the wheel and a drag elsewhere
//! zoom and pan the time, a double click shows it all.

use std::sync::Arc;

use egui::{Id, Stroke, Ui};
use egui_plot::{AxisHints, GridMark, Line, Plot, PlotPoints, Points};
use flight_commands::{Call, Session};
use flight_model::{BatteryChannel, BatteryId, Channel, FlightLog};
use serde_json::json;

use super::pyramid::Pyramid;
use super::states::{self, Lane};
use crate::shell::clock;
use crate::theme;
use crate::ui::icons::Icon;
use crate::ui::widgets;
use crate::units::Units;

/// Points drawn per point of width at most: more adds nothing visible
const POINTS_PER_PIXEL: f32 = 3.0;
/// How close to the playhead, in points, the pointer grabs it
const GRAB_DISTANCE: f32 = 5.0;
/// The height of the row of values above a chart
const VALUES_HEIGHT: f32 = 14.0;

/// A chart, and the panel showing it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chart {
    Height,
    Speed,
    Battery,
    DistanceToHome,
    /// The states as lanes, on the same time axis
    States,
}

impl Chart {
    pub const ALL: [Chart; 4] = [
        Chart::Height,
        Chart::Speed,
        Chart::Battery,
        Chart::DistanceToHome,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Chart::Height => "Height",
            Chart::Speed => "Speed",
            Chart::Battery => "Battery",
            Chart::DistanceToHome => "Distance to home",
            Chart::States => "States",
        }
    }

    /// The channels drawn, each in its color
    fn channels(self) -> &'static [Channel] {
        match self {
            Chart::Height => &[Channel::HeightAboveTakeoff],
            Chart::Speed => &[Channel::HorizontalSpeed, Channel::VerticalSpeed],
            Chart::Battery => &[Channel::Battery(
                BatteryId::Total,
                BatteryChannel::ChargeLevel,
            )],
            Chart::DistanceToHome => &[Channel::DistanceToHome],
            Chart::States => &[],
        }
    }

    /// Decimals of the values shown
    fn precision(self) -> usize {
        match self {
            Chart::Height | Chart::Speed => 1,
            Chart::Battery | Chart::DistanceToHome | Chart::States => 0,
        }
    }
}

/// What the charts share between frames
#[derive(Default)]
pub struct ChartsView {
    flight: Option<Arc<FlightLog>>,
    /// The levels of each drawn channel
    pyramids: Vec<(Channel, Pyramid)>,
    /// The lanes of the states
    lanes: Vec<Lane>,
    /// The time under the pointer, on any chart, last frame: every chart shows its values there
    hover: Option<f64>,
    /// The pointer was close enough to the playhead to grab it, last frame
    near_playhead: bool,
    /// The chart whose playhead is being dragged
    scrubbing: Option<Chart>,
    /// What the charts see this frame, shown from the next one
    next_hover: Option<f64>,
    next_near_playhead: bool,
}

impl ChartsView {
    fn pyramid(&self, channel: Channel) -> Option<&Pyramid> {
        self.pyramids
            .iter()
            .find(|(c, _)| *c == channel)
            .map(|(_, p)| p)
    }

    /// The levels of the flight's channels, built once per flight
    fn prepare(&mut self, flight: &Arc<FlightLog>) {
        if self.flight.as_ref().is_some_and(|f| Arc::ptr_eq(f, flight)) {
            return;
        }
        self.pyramids = Chart::ALL
            .iter()
            .flat_map(|chart| chart.channels())
            .filter_map(|&channel| {
                let series = flight.series(channel).filter(|s| s.has_values())?;
                Some((channel, Pyramid::new(&flight.timeline, series)))
            })
            .collect();
        self.lanes = states::lanes(flight);
        self.flight = Some(flight.clone());
    }

    /// Once every panel is drawn: what the charts saw becomes what they show. A chart drawn
    /// before the hovered one learns the time a frame late, so a change asks for one more.
    pub fn end_frame(&mut self, ctx: &egui::Context) {
        if self.next_hover != self.hover || self.next_near_playhead != self.near_playhead {
            ctx.request_repaint();
        }
        // A drag ended while its chart wasn't drawn
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.scrubbing = None;
        }
        self.hover = self.next_hover.take();
        self.near_playhead = std::mem::take(&mut self.next_near_playhead);
    }
}

pub fn ui(
    ui: &mut Ui,
    view: &mut ChartsView,
    session: &Session,
    units: Units,
    calls: &mut Vec<Call>,
    chart: Chart,
) {
    let Some(flight) = session.flight() else {
        return;
    };
    view.prepare(flight);
    let has_data = match chart {
        Chart::States => !view.lanes.is_empty(),
        _ => chart.channels().iter().any(|&c| view.pyramid(c).is_some()),
    };
    if !has_data {
        let detail = format!("This log has no {}", chart.title().to_lowercase());
        widgets::placeholder(ui, Icon::Chart, chart.title(), &detail);
        return;
    }

    let area = ui.max_rect();
    let start = flight.timeline.t.first().copied().unwrap_or(0.0);
    let end = flight.timeline.t.last().copied().unwrap_or(start);
    let playhead = session.playhead();
    let scrubbing = view.scrubbing.is_some();
    // The values shown: under the pointer, on any chart, else at the playhead
    let hover = view.hover.filter(|_| !scrubbing);
    let grab = view.near_playhead || scrubbing;
    // The vertical lines are known once the chart is drawn, but go under its curves: their place
    // is kept here, before them
    let lines = ui.painter().add(egui::Shape::Noop);

    ui.spacing_mut().item_spacing.y = 0.0;
    if chart != Chart::States {
        values(
            ui,
            chart,
            flight,
            units,
            hover.unwrap_or(playhead),
            hover,
            start,
        );
    }
    // One group per flight, so that a new flight starts unzoomed
    let group = Id::unique(("charts", Arc::as_ptr(flight)));
    let plot = Plot::new(("chart", chart, Arc::as_ptr(flight)))
        .height(ui.available_height())
        .link_axis(group, [true, false])
        .default_x_bounds(start, end)
        .allow_zoom([true, false])
        .allow_scroll([true, false])
        // Grabbing the playhead drags it rather than the time
        .allow_drag([!grab, false])
        .allow_boxed_zoom(false)
        .show_background(false)
        .show_crosshair(false)
        .grid_color(theme::line())
        .grid_spacing(egui::Rangef::new(14.0, 120.0))
        .custom_x_axes(vec![axis(AxisHints::new_x())
            .formatter(move |mark, _| signed_clock(mark.value - start))
            // Closer than the default, for charts side by side
            .label_spacing(egui::Rangef::new(40.0, 56.0))])
        .label_formatter(|_| None);
    let plot = if chart == Chart::States {
        // One lane per unit of the y axis, the first at the top, named on the axis
        let count = view.lanes.len();
        let names: Vec<&'static str> = view.lanes.iter().map(|lane| lane.name).collect();
        plot.default_y_bounds(0.0, count as f64)
            .show_grid([false, false])
            .y_grid_spacer(move |_| {
                (0..count)
                    .map(|i| GridMark {
                        value: states::lane_center(i, count),
                        step_size: 1.0,
                    })
                    .collect()
            })
            .custom_y_axes(vec![axis(AxisHints::new_y())
                .formatter(move |mark, _| {
                    states::lane_at(mark.value, count)
                        .and_then(|i| names.get(i))
                        .map_or_else(String::new, |name| (*name).to_owned())
                })
                .label_spacing(egui::Rangef::new(8.0, 10.0))
                .min_thickness(110.0)])
    } else {
        plot.auto_bounds([false, true])
            .custom_y_axes(vec![axis(AxisHints::new_y())
                .label_spacing(egui::Rangef::new(14.0, 20.0))
                .min_thickness(36.0)])
    };
    let response = plot.show(ui, |plot_ui| {
        let bounds = plot_ui.plot_bounds();
        let (from, to) = (bounds.min()[0], bounds.max()[0]);
        let width = plot_ui.response().rect.width();
        let max = (width * POINTS_PER_PIXEL).max(64.0) as usize;
        for &channel in chart.channels() {
            let Some(pyramid) = view.pyramid(channel) else {
                continue;
            };
            let color = theme::channel_color(channel);
            let quantity = channel.info().quantity;
            for (part, mut points) in runs(pyramid.visible(from, to, max)).enumerate() {
                for point in &mut points {
                    point[1] = units.convert(quantity, point[1]);
                }
                plot_ui.line(
                    Line::new(channel.label(), PlotPoints::new(points))
                        .id(("line", channel.id(), part))
                        .color(color)
                        .width(1.5)
                        // The pyramid already thins the points: egui_plot's own bands draw
                        // steep segments thinner than flat ones
                        .allow_band(false)
                        .allow_hover(false),
                );
            }
        }
        if let Some(t) = hover {
            for &channel in chart.channels() {
                let Some(value) = flight.value_at(channel, t).filter(|v| v.is_finite()) else {
                    continue;
                };
                let value = units.convert(channel.info().quantity, value);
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
    let transform = response.transform;
    let frame = *transform.frame();
    let x_of = |t: f64| transform.position_from_point_x(t);
    let t_of = |x: f32| {
        transform
            .value_from_position(egui::pos2(x, frame.center().y))
            .x
    };

    // The pointer counts anywhere over the panel, values included, at the time under it
    let pointer = ui
        .ctx()
        .pointer_hover_pos()
        .filter(|p| frame.x_range().contains(p.x) && ui.rect_contains_pointer(area));
    let near_playhead = pointer.is_some_and(|p| (p.x - x_of(playhead)).abs() <= GRAB_DISTANCE);
    if let Some(p) = pointer {
        view.next_hover = Some(t_of(p.x));
    }
    view.next_near_playhead |= near_playhead;

    let mut seek = None;
    if response.response.clicked() {
        seek = response.response.interact_pointer_pos().map(|p| t_of(p.x));
    }
    // A press on the playhead drags it until the button is released, wherever the pointer goes
    if view.near_playhead && near_playhead && ui.input(|i| i.pointer.primary_pressed()) {
        view.scrubbing = Some(chart);
    }
    if view.scrubbing == Some(chart) {
        let (down, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
        match (down, at) {
            (true, Some(at)) => seek = Some(t_of(at.x)),
            _ => view.scrubbing = None,
        }
    }
    if scrubbing || near_playhead {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    // The pointer's line, and the playhead's over it
    let line = |x: f32, stroke: Stroke| {
        frame
            .x_range()
            .contains(x)
            .then(|| egui::Shape::vline(x, frame.y_range(), stroke))
    };
    let pointer_x = pointer.map(|p| p.x).or(hover.map(x_of));
    let width = if grab || near_playhead { 2.0 } else { 1.0 };
    let shapes: Vec<egui::Shape> = [
        pointer_x
            .filter(|_| !scrubbing)
            .and_then(|x| line(x, Stroke::new(1.0, theme::ink_4()))),
        line(x_of(playhead), Stroke::new(width, theme::ink())),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The spans of the states go under the lines, their names over them
    let shapes = if chart == Chart::States {
        let mut all = states::fills(&view.lanes, &transform);
        all.extend(shapes);
        states::labels(&ui.painter().with_clip_rect(frame), &view.lanes, &transform);
        state_tooltip(
            &view.lanes,
            &response.response,
            pointer,
            &t_of,
            &transform,
            start,
        );
        all
    } else {
        shapes
    };
    ui.painter().set(lines, egui::Shape::Vec(shapes));

    if let Some(t) = seek {
        calls.push(Call::new(
            "playback_seek",
            json!({ "t": t.clamp(start, end) }),
        ));
    }
}

/// The value of each channel in its color at a time: the hovered one, shown after them, else the
/// playhead. The chart's name is on its tab.
fn values(
    ui: &mut Ui,
    chart: Chart,
    flight: &FlightLog,
    units: Units,
    t: f64,
    hover: Option<f64>,
    start: f64,
) {
    // A row of text, not of controls: as high as the text, right under the tab
    let previous = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = VALUES_HEIGHT;
    ui.horizontal(|ui| {
        ui.set_height(VALUES_HEIGHT);
        ui.spacing_mut().item_spacing.x = 8.0;
        let several = chart.channels().len() > 1;
        for &channel in chart.channels() {
            if !flight.series(channel).is_some_and(|s| s.has_values()) {
                continue;
            }
            let quantity = channel.info().quantity;
            let value = flight
                .value_at(channel, t)
                .filter(|v| v.is_finite())
                .map_or_else(
                    || "—".to_owned(),
                    |v| widgets::number(units.convert(quantity, v), chart.precision()),
                );
            let unit = units.unit(quantity);
            let text = if several {
                format!("{} {value} {unit}", short_label(channel))
            } else {
                format!("{value} {unit}")
            };
            ui.label(
                egui::RichText::new(text)
                    .font(theme::mono(11.0))
                    .color(theme::channel_color(channel)),
            );
        }
        if let Some(t) = hover {
            ui.label(
                egui::RichText::new(format!("at {}", signed_clock(t - start)))
                    .font(theme::mono(11.0))
                    .color(theme::ink_4()),
            );
        }
    });
    ui.spacing_mut().interact_size.y = previous;
}

/// The value under the pointer, with its times, on the lanes of the states
fn state_tooltip(
    lanes: &[Lane],
    response: &egui::Response,
    pointer: Option<egui::Pos2>,
    t_of: &dyn Fn(f32) -> f64,
    transform: &egui_plot::PlotTransform,
    start: f64,
) {
    let Some(p) = pointer.filter(|p| transform.frame().contains(*p)) else {
        return;
    };
    let y = transform.value_from_position(p).y;
    let Some(span) =
        states::lane_at(y, lanes.len()).and_then(|i| states::span_at(&lanes[i], t_of(p.x)))
    else {
        return;
    };
    let text = format!(
        "{}  {} – {}",
        span.label,
        signed_clock(span.from - start),
        signed_clock(span.to - start)
    );
    // At once and while the pointer moves, not after it rests as egui's tooltips do
    egui::Tooltip::for_widget(response).at_pointer().show(|ui| {
        ui.label(
            egui::RichText::new(text)
                .font(theme::mono(11.0))
                .color(theme::ink()),
        );
    });
}

/// A time from the start of the log, negative before it
fn signed_clock(seconds: f64) -> String {
    if seconds < -0.5 {
        format!("-{}", clock(-seconds))
    } else {
        clock(seconds)
    }
}

/// Tick labels small and quiet, in the mono font of the values
fn axis(hints: AxisHints<'_>) -> AxisHints<'_> {
    hints
        .tick_label_font(theme::mono(10.0))
        .tick_label_color(theme::ink_3())
}

/// How a channel is named next to another in a chart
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
