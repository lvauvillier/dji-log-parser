//! The states of the flight as lanes on the time axis of the charts: one lane per state, its
//! values as colored spans named inside when they fit

use egui::{Color32, CornerRadius, Painter, Rect, Shape};
use egui_plot::PlotTransform;
use flight_model::{Channel, Flag, FlightLog};

use crate::theme;

/// The states shown, in this order, then the flags that were on at least once
const CHANNELS: [Channel; 8] = [
    Channel::FlightMode,
    Channel::GoHomeStatus,
    Channel::OnGround,
    Channel::MotorsOn,
    Channel::RemoteModeSwitch,
    Channel::GimbalMode,
    Channel::PositionSource,
    Channel::RtkSolution,
];

/// Room between two lanes, and between two spans, in points
const LANE_GAP: f32 = 3.0;
const SPAN_GAP: f32 = 1.0;

pub struct Lane {
    pub name: &'static str,
    pub spans: Vec<Span>,
}

pub struct Span {
    pub from: f64,
    pub to: f64,
    pub label: String,
    pub color: Color32,
}

/// The lanes of a flight: the states that have at least one value drawn
pub fn lanes(flight: &FlightLog) -> Vec<Lane> {
    let flags = flight
        .channels()
        .filter(|channel| matches!(channel, Channel::Flag(_)));
    let times = &flight.timeline.t;
    CHANNELS
        .into_iter()
        .chain(flags)
        .filter_map(|channel| {
            let states = flight.states(channel)?;
            let spans: Vec<Span> = states
                .runs(times.len())
                .filter_map(|(start, end, value)| {
                    let color = theme::state_color(channel, value)?;
                    Some(Span {
                        from: *times.get(start)?,
                        to: *times.get(end).or(times.last())?,
                        label: value.label.clone(),
                        color,
                    })
                })
                .collect();
            (!spans.is_empty()).then(|| Lane {
                name: name(channel),
                spans,
            })
        })
        .collect()
}

/// The name of a lane, on the left axis
fn name(channel: Channel) -> &'static str {
    match channel {
        Channel::FlightMode => "Flight mode",
        Channel::GoHomeStatus => "Return home",
        Channel::OnGround => "Flight",
        Channel::MotorsOn => "Motors",
        Channel::RemoteModeSwitch => "Mode switch",
        Channel::GimbalMode => "Gimbal",
        Channel::PositionSource => "Position",
        Channel::RtkSolution => "RTK",
        Channel::Flag(flag) => match flag {
            Flag::CompassError => "Compass error",
            Flag::Vibrating => "Vibrating",
            Flag::OutOfLimit => "Out of limit",
            Flag::MotorBlocked => "Motor blocked",
            Flag::NotEnoughForce => "Not enough force",
            Flag::LowBattery => "Low battery",
            Flag::CriticalBattery => "Critical battery",
            Flag::AvoidingObstacle => "Avoiding obstacle",
            Flag::Braking => "Braking",
            Flag::NearDistanceLimit => "Near distance limit",
            Flag::NearHeightLimit => "Near height limit",
        },
        _ => "",
    }
}

/// The value of the plot's y axis at the middle of a lane: the first lane is at the top
pub fn lane_center(index: usize, count: usize) -> f64 {
    (count - index) as f64 - 0.5
}

/// The lane at a value of the y axis
pub fn lane_at(y: f64, count: usize) -> Option<usize> {
    let from_top = count as f64 - y;
    (from_top >= 0.0 && from_top < count as f64).then_some(from_top as usize)
}

/// The rectangle of a lane in the plot
fn lane_rect(transform: &PlotTransform, index: usize, count: usize) -> Rect {
    let center = lane_center(index, count);
    let top = transform.position_from_point_y(center + 0.5);
    let bottom = transform.position_from_point_y(center - 0.5);
    let frame = transform.frame();
    Rect::from_x_y_ranges(
        frame.x_range(),
        (top + LANE_GAP / 2.0)..=(bottom - LANE_GAP / 2.0),
    )
}

/// The fills of the spans, to draw under the lines of the pointer and the playhead
pub fn fills(lanes: &[Lane], transform: &PlotTransform) -> Vec<Shape> {
    let frame = *transform.frame();
    let mut shapes = Vec::new();
    for (index, lane) in lanes.iter().enumerate() {
        let lane_rect = lane_rect(transform, index, lanes.len());
        for span in &lane.spans {
            let Some(rect) = span_rect(transform, lane_rect, span, frame) else {
                continue;
            };
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(2), span.color));
        }
    }
    shapes
}

/// The names of the spans that fit in them, over the lines
pub fn labels(painter: &Painter, lanes: &[Lane], transform: &PlotTransform) {
    let frame = *transform.frame();
    let font = theme::body(11.0);
    for (index, lane) in lanes.iter().enumerate() {
        let lane_rect = lane_rect(transform, index, lanes.len());
        if lane_rect.height() < 10.0 {
            return;
        }
        for span in &lane.spans {
            let Some(rect) = span_rect(transform, lane_rect, span, frame) else {
                continue;
            };
            let ink = ink_on(span.color);
            let galley = painter.layout_no_wrap(span.label.clone(), font.clone(), ink);
            if galley.size().x + 8.0 > rect.width() {
                continue;
            }
            let at = egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, ink);
        }
    }
}

/// A span's rectangle in its lane, cut to the plot; None when out of it
fn span_rect(transform: &PlotTransform, lane: Rect, span: &Span, frame: Rect) -> Option<Rect> {
    let left = transform.position_from_point_x(span.from) + SPAN_GAP / 2.0;
    let right = transform.position_from_point_x(span.to) - SPAN_GAP / 2.0;
    let left = left.max(frame.left());
    let right = right.min(frame.right());
    // A span of a frame or two still shows
    (right > left - 3.0)
        .then(|| Rect::from_x_y_ranges(left..=right.max(left + 3.0), lane.y_range()))
}

/// Dark text on a light fill, light text on a dark one
fn ink_on(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    if luminance > 150.0 {
        theme::chrome()
    } else {
        theme::ink()
    }
}

/// The span under a time in a lane
pub fn span_at(lane: &Lane, t: f64) -> Option<&Span> {
    lane.spans.iter().find(|s| (s.from..s.to).contains(&t))
}
