//! The catalog row of a flight, computed from the model.

use std::ops::Range;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::{BatteryChannel, BatteryId, Channel, EventKind, FlightLog, Phase, Series, Severity};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Summary {
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    /// Seconds from the first to the last frame
    pub duration: f64,
    /// Seconds in the air, none when the log can't tell
    pub air_time: Option<f64>,
    pub takeoffs: Option<u32>,
    /// Latitude and longitude of the first position in the air, or else the first position
    pub takeoff_position: Option<[f64; 2]>,
    pub area: Option<Area>,
    /// Meters
    pub max_distance_to_home: Option<f64>,
    /// Meters
    pub distance_traveled: Option<f64>,
    /// Meters above takeoff
    pub max_height: Option<f64>,
    /// Meters per second
    pub max_horizontal_speed: Option<f64>,
    /// Meters per second
    pub max_ascent_speed: Option<f64>,
    /// Meters per second, positive
    pub max_descent_speed: Option<f64>,
    /// Percentage points of charge used
    pub charge_used: Option<f64>,
    /// Volts
    pub lowest_cell_voltage: Option<f64>,
    pub photos: u32,
    pub videos: u32,
    /// Events of warning severity or higher
    pub warnings: u32,
}

/// Bounding box of the positions, in degrees
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Area {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

pub(crate) fn summary(log: &FlightLog, airborne: Option<&[Range<usize>]>) -> Summary {
    let timeline = &log.timeline;
    let series = |channel| log.series.get(&channel);
    let max = |channel| series(channel).and_then(|s| fold(s, f64::max));
    let min = |channel| series(channel).and_then(|s| fold(s, f64::min));

    let positions: Vec<(usize, [f64; 2])> =
        match (series(Channel::Latitude), series(Channel::Longitude)) {
            (Some(lat), Some(lon)) => (0..timeline.len())
                .map(|i| (i, [lat.get(i), lon.get(i)]))
                .filter(|(_, [lat, lon])| !lat.is_nan() && !lon.is_nan())
                .collect(),
            _ => Vec::new(),
        };
    let first_takeoff = airborne
        .and_then(|segments| segments.first())
        .map(|s| s.start);
    let takeoff_position = first_takeoff
        .and_then(|frame| positions.iter().find(|(i, _)| *i >= frame))
        .or(positions.first())
        .map(|(_, position)| *position);
    let area = positions
        .iter()
        .fold(None, |area: Option<Area>, (_, [lat, lon])| {
            Some(match area {
                None => Area {
                    south: *lat,
                    west: *lon,
                    north: *lat,
                    east: *lon,
                },
                Some(a) => Area {
                    south: a.south.min(*lat),
                    west: a.west.min(*lon),
                    north: a.north.max(*lat),
                    east: a.east.max(*lon),
                },
            })
        });

    let air_time = airborne.map(|_| {
        log.phases
            .iter()
            .filter(|(_, phase)| *phase != Phase::Ground)
            .map(|(range, _)| range.end - range.start)
            // `sum` of no f64 is -0.0
            .fold(0.0, |total, time| total + time)
    });

    let charge = series(Channel::Battery(
        BatteryId::Total,
        BatteryChannel::ChargeLevel,
    ));
    let charge_used = charge.and_then(|charge| {
        let mut values = charge.iter().filter(|v| !v.is_nan());
        let first = values.next()?;
        Some(first - values.last().unwrap_or(first))
    });
    let lowest_cell_voltage = log
        .series
        .iter()
        .filter(|(channel, _)| {
            matches!(channel, Channel::Battery(_, BatteryChannel::CellVoltage(_)))
        })
        .filter_map(|(_, series)| fold(series, f64::min))
        .reduce(f64::min);

    let count = |kind| log.events.iter().filter(|e| e.kind == kind).count() as u32;

    Summary {
        start: timeline.date_time(timeline.t.first().copied().unwrap_or(0.0)),
        end: timeline.date_time(timeline.t.last().copied().unwrap_or(0.0)),
        duration: timeline.duration(),
        air_time,
        takeoffs: airborne.map(|segments| segments.len() as u32),
        takeoff_position,
        area,
        max_distance_to_home: max(Channel::DistanceToHome),
        distance_traveled: series(Channel::DistanceTraveled).and_then(last_value),
        max_height: max(Channel::HeightAboveTakeoff),
        max_horizontal_speed: max(Channel::HorizontalSpeed),
        max_ascent_speed: max(Channel::VerticalSpeed).filter(|v| *v > 0.0),
        max_descent_speed: min(Channel::VerticalSpeed).filter(|v| *v < 0.0).map(|v| -v),
        charge_used,
        lowest_cell_voltage,
        photos: count(EventKind::Photo),
        videos: count(EventKind::VideoStart),
        warnings: log
            .events
            .iter()
            .filter(|e| e.severity >= Severity::Warning)
            .count() as u32,
    }
}

/// Folds the values that aren't missing
fn fold(series: &Series, f: fn(f64, f64) -> f64) -> Option<f64> {
    series.iter().filter(|v| !v.is_nan()).reduce(f)
}

fn last_value(series: &Series) -> Option<f64> {
    (0..series.len())
        .rev()
        .map(|i| series.get(i))
        .find(|v| !v.is_nan())
}
