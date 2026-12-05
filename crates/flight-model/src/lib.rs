//! The flight model of the log viewer: what every panel, exporter and report reads, filled by the
//! importers of `flight-import` and knowing no log format.
//!
//! Its structure follows the telemetry store of [Sam](https://github.com/tudsat-rocket/sam), the
//! ground station of TUDSaT (channels with typed access, sampled series and states), adapted to
//! logs that are complete when loaded: one time axis for all the frame channels, states stored as
//! their changes, and phases and a summary computed once.

use std::collections::BTreeMap;
use std::ops::Range;

use serde::Serialize;

mod channel;
mod data;
mod meta;
mod phases;
mod summary;
mod timeline;
pub mod typed;

pub use channel::*;
pub use data::*;
pub use meta::*;
pub use phases::Phase;
pub use summary::{Area, Summary};
pub use timeline::Timeline;

/// One log file: one flight, which may have no takeoff or several
#[derive(Debug, Clone, Serialize)]
pub struct FlightLog {
    pub meta: LogMeta,
    pub timeline: Timeline,
    /// Sampled channels, one value per frame
    pub series: BTreeMap<Channel, Series>,
    /// State channels, as their changes
    pub states: BTreeMap<Channel, States>,
    /// Sorted by time
    pub events: Vec<Event>,
    /// Over the whole log, in seconds
    pub phases: Vec<(Range<f64>, Phase)>,
    pub summary: Summary,
}

/// What an importer gives to build a flight
#[derive(Debug, Clone, Default)]
pub struct FlightData {
    pub meta: LogMeta,
    pub timeline: Timeline,
    pub series: BTreeMap<Channel, Series>,
    pub states: BTreeMap<Channel, States>,
    pub events: Vec<Event>,
}

/// A position of the flight
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TrackPoint {
    /// Index of the frame
    pub frame: usize,
    /// Seconds since the first frame
    pub t: f64,
    pub latitude: f64,
    pub longitude: f64,
    /// Meters above sea level, when known
    pub altitude: Option<f64>,
}

/// Which events to look for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventFilter {
    Any,
    Kind(EventKind),
    /// This severity or higher
    Severity(Severity),
}

impl EventFilter {
    fn matches(self, event: &Event) -> bool {
        match self {
            EventFilter::Any => true,
            EventFilter::Kind(kind) => event.kind == kind,
            EventFilter::Severity(severity) => event.severity >= severity,
        }
    }
}

impl FlightLog {
    /// Builds a flight: adds the derived channels, the phases with their takeoff and landing
    /// events, and the summary.
    ///
    /// Panics when a series doesn't have one value per frame.
    pub fn new(data: FlightData) -> Self {
        let FlightData {
            meta,
            timeline,
            mut series,
            states,
            mut events,
        } = data;
        for (channel, values) in &series {
            assert_eq!(
                values.len(),
                timeline.len(),
                "{channel:?} doesn't have one value per frame"
            );
        }
        derive(&timeline, &mut series);

        let airborne = phases::airborne_segments(
            &timeline,
            states.get(&Channel::MotorsOn),
            states.get(&Channel::OnGround),
        );
        let phases = phases::phases(
            &timeline,
            airborne.as_deref().unwrap_or_default(),
            states.get(&Channel::FlightMode),
        );
        for segment in airborne.iter().flatten() {
            events.push(Event {
                t: timeline.t[segment.start],
                kind: EventKind::Takeoff,
                severity: Severity::Info,
                message: None,
            });
            // A log that ends in the air has no landing
            if segment.end < timeline.len() {
                events.push(Event {
                    t: timeline.t[segment.end],
                    kind: EventKind::Landing,
                    severity: Severity::Info,
                    message: None,
                });
            }
        }
        events.sort_by(|a, b| a.t.total_cmp(&b.t));

        let mut log = FlightLog {
            meta,
            timeline,
            series,
            states,
            events,
            phases,
            summary: Summary::default(),
        };
        log.summary = summary::summary(&log, airborne.as_deref());
        log
    }

    /// The channels the flight has
    pub fn channels(&self) -> impl Iterator<Item = Channel> + '_ {
        self.series.keys().chain(self.states.keys()).copied()
    }

    pub fn has(&self, channel: Channel) -> bool {
        self.series.contains_key(&channel) || self.states.contains_key(&channel)
    }

    pub fn series(&self, channel: Channel) -> Option<&Series> {
        self.series.get(&channel)
    }

    pub fn states(&self, channel: Channel) -> Option<&States> {
        self.states.get(&channel)
    }

    /// The value of a sampled channel at a time, interpolated between the frames around it,
    /// except across a gap. None for a state channel or out of the log.
    pub fn value_at(&self, channel: Channel, t: f64) -> Option<f64> {
        let series = self.series.get(&channel)?;
        let timeline = &self.timeline;
        let i = timeline.frame_at(t)?;
        let a = series.get(i);
        if i + 1 >= timeline.len() || timeline.is_gap(i) {
            return (i + 1 < timeline.len() || t <= timeline.t[i]).then_some(a);
        }
        let b = series.get(i + 1);
        let span = timeline.t[i + 1] - timeline.t[i];
        if a.is_nan() || b.is_nan() || span <= 0.0 {
            return Some(a);
        }
        let f = (t - timeline.t[i]) / span;
        let value = if channel.info().wraps {
            let delta = (b - a + 540.0).rem_euclid(360.0) - 180.0;
            (a + delta * f).rem_euclid(360.0)
        } else {
            a + (b - a) * f
        };
        Some(value)
    }

    /// The value of a state channel at a time: the last change at or before it
    pub fn state_at(&self, channel: Channel, t: f64) -> Option<&StateValue> {
        self.states
            .get(&channel)?
            .at_frame(self.timeline.frame_at(t)?)
    }

    /// The first event after a time
    pub fn next_event_after(&self, t: f64, filter: EventFilter) -> Option<&Event> {
        let start = self.events.partition_point(|e| e.t <= t);
        self.events[start..].iter().find(|e| filter.matches(e))
    }

    /// The last event before a time
    pub fn previous_event_before(&self, t: f64, filter: EventFilter) -> Option<&Event> {
        let end = self.events.partition_point(|e| e.t < t);
        self.events[..end].iter().rev().find(|e| filter.matches(e))
    }

    /// The changes of a state channel after its first value: the time of each and the new value
    pub fn state_changes(&self, channel: Channel) -> impl Iterator<Item = (f64, &StateValue)> + '_ {
        let states = self.states.get(&channel);
        states
            .into_iter()
            .flat_map(|states| states.transitions.iter().skip(1))
            .filter_map(move |&(frame, value)| {
                let t = *self.timeline.t.get(frame as usize)?;
                Some((t, states?.values.get(value as usize)?))
            })
    }

    /// The first change of a state channel after a time
    pub fn next_state_change_after(&self, channel: Channel, t: f64) -> Option<(f64, &StateValue)> {
        self.state_changes(channel).find(|(at, _)| *at > t)
    }

    /// The last change of a state channel before a time
    pub fn previous_state_change_before(
        &self,
        channel: Channel,
        t: f64,
    ) -> Option<(f64, &StateValue)> {
        self.state_changes(channel)
            .take_while(|(at, _)| *at < t)
            .last()
    }

    /// The positions of the flight: the frames without position are left out
    pub fn track(&self) -> Vec<TrackPoint> {
        let (Some(latitude), Some(longitude)) = (
            self.series(Channel::Latitude),
            self.series(Channel::Longitude),
        ) else {
            return Vec::new();
        };
        let altitude = self.series(Channel::AltitudeMsl);
        (0..self.timeline.len())
            .filter_map(|frame| {
                let (lat, lon) = (latitude.get(frame), longitude.get(frame));
                (!lat.is_nan() && !lon.is_nan()).then(|| TrackPoint {
                    frame,
                    t: self.timeline.t[frame],
                    latitude: lat,
                    longitude: lon,
                    altitude: altitude.map(|a| a.get(frame)).filter(|a| !a.is_nan()),
                })
            })
            .collect()
    }

    /// The phase at a time
    pub fn phase_at(&self, t: f64) -> Option<Phase> {
        self.phases
            .iter()
            .find(|(range, _)| range.contains(&t))
            .or(self.phases.last().filter(|(range, _)| range.end == t))
            .map(|(_, phase)| *phase)
    }
}

/// Adds the channels computed from others, when those are there
fn derive(timeline: &Timeline, series: &mut BTreeMap<Channel, Series>) {
    let frames = timeline.len();
    let get = |series: &BTreeMap<Channel, Series>, channel| series.get(&channel).cloned();

    if let (Some(h), Some(v)) = (
        get(series, Channel::HorizontalSpeed),
        get(series, Channel::VerticalSpeed),
    ) {
        let speed = (0..frames)
            .map(|i| h.get(i).hypot(v.get(i)) as f32)
            .collect();
        series.insert(Channel::Derived(Derived::Speed3d), Series::F32(speed));
    }

    let battery = |channel| Channel::Battery(BatteryId::Total, channel);
    if let (Some(voltage), Some(current)) = (
        get(series, battery(BatteryChannel::Voltage)),
        get(series, battery(BatteryChannel::Current)),
    ) {
        let power: Vec<f32> = (0..frames)
            .map(|i| (voltage.get(i) * current.get(i)) as f32)
            .collect();
        let mut energy = Vec::with_capacity(frames);
        let mut total = 0.0f64;
        for i in 0..frames {
            if i > 0 && !timeline.is_gap(i - 1) {
                let (a, b) = (f64::from(power[i - 1]), f64::from(power[i]));
                if !a.is_nan() && !b.is_nan() {
                    total += (a + b) / 2.0 * (timeline.t[i] - timeline.t[i - 1]) / 3600.0;
                }
            }
            energy.push(total as f32);
        }
        series.insert(Channel::Derived(Derived::BatteryPower), Series::F32(power));
        series.insert(Channel::Derived(Derived::EnergyUsed), Series::F32(energy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flight of 60 s at 10 Hz: on the ground 10 s, in the air 40 s, on the ground 10 s
    fn flight() -> FlightLog {
        let frames = 600;
        let t: Vec<f64> = (0..frames).map(|i| i as f64 / 10.0).collect();
        let airborne = |i: usize| (100..500).contains(&i);
        let mut series = BTreeMap::new();
        let height: Vec<f32> = (0..frames)
            .map(|i| if airborne(i) { 30.0 } else { 0.0 })
            .collect();
        series.insert(Channel::HeightAboveTakeoff, Series::F32(height));
        series.insert(
            Channel::Attitude(Angle::Yaw),
            Series::F32(
                (0..frames)
                    .map(|i| if i % 2 == 0 { 350.0 } else { 10.0 })
                    .collect(),
            ),
        );
        series.insert(
            Channel::Latitude,
            Series::F64(
                (0..frames)
                    .map(|i| {
                        if i < 5 {
                            f64::NAN
                        } else {
                            48.0 + i as f64 * 1e-6
                        }
                    })
                    .collect(),
            ),
        );
        series.insert(Channel::Longitude, Series::F64(vec![2.0; frames]));
        let mut states = BTreeMap::new();
        states.insert(
            Channel::MotorsOn,
            States::from_frames((0..frames).map(|i| StateValue::bool((50..550).contains(&i)))),
        );
        states.insert(
            Channel::OnGround,
            States::from_frames((0..frames).map(|i| StateValue::bool(!airborne(i)))),
        );
        states.insert(
            Channel::FlightMode,
            States::from_frames((0..frames).map(|i| match i {
                ..300 => StateValue::new("GPS", StateCategory::Positioning),
                300..400 => StateValue::new("Waypoints", StateCategory::Intelligent),
                _ => StateValue::new("GPS", StateCategory::Positioning),
            })),
        );
        FlightLog::new(FlightData {
            timeline: Timeline::new(None, t),
            series,
            states,
            events: vec![Event {
                t: 20.0,
                kind: EventKind::Photo,
                severity: Severity::Info,
                message: None,
            }],
            ..FlightData::default()
        })
    }

    #[test]
    fn air_time_counts_only_the_airborne_phase() {
        let log = flight();
        assert_eq!(log.summary.duration, 59.9);
        assert_eq!(log.summary.air_time, Some(40.0));
        assert_eq!(log.summary.takeoffs, Some(1));
        assert_eq!(log.summary.max_height, Some(30.0));
        assert_eq!(log.summary.photos, 1);
    }

    #[test]
    fn takeoff_and_landing_are_events() {
        let log = flight();
        let kinds: Vec<EventKind> = log.events.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [EventKind::Takeoff, EventKind::Photo, EventKind::Landing]
        );
        assert_eq!(log.phase_at(30.0), Some(Phase::Flight));
        assert_eq!(log.phase_at(55.0), Some(Phase::Ground));
    }

    #[test]
    fn takeoff_position_is_the_first_position_in_the_air() {
        let log = flight();
        let [lat, _] = log.summary.takeoff_position.unwrap();
        assert!((lat - (48.0 + 100.0 * 1e-6)).abs() < 1e-9);
    }

    #[test]
    fn track_leaves_out_the_frames_without_position() {
        let log = flight();
        let track = log.track();
        assert_eq!(track.len(), 595);
        assert_eq!(track[0].frame, 5);
        assert_eq!(track[0].t, 0.5);
        assert_eq!(track[0].altitude, None);
    }

    #[test]
    fn yaw_is_interpolated_the_short_way_round() {
        let log = flight();
        let yaw = log.value_at(Channel::Attitude(Angle::Yaw), 0.05).unwrap();
        assert!(
            (yaw - 0.0).abs() < 1e-6 || (yaw - 360.0).abs() < 1e-6,
            "{yaw}"
        );
        let height = log.value_at(Channel::HeightAboveTakeoff, 9.95).unwrap();
        assert!((height - 15.0).abs() < 1e-3, "{height}");
        assert_eq!(log.value_at(Channel::HeightAboveTakeoff, -1.0), None);
        assert_eq!(log.value_at(Channel::HeightAboveTakeoff, 100.0), None);
    }

    #[test]
    fn events_are_found_from_a_time() {
        let log = flight();
        let next = log.next_event_after(10.0, EventFilter::Any).unwrap();
        assert_eq!(next.kind, EventKind::Photo);
        let previous = log
            .previous_event_before(20.0, EventFilter::Kind(EventKind::Takeoff))
            .unwrap();
        assert_eq!(previous.t, 10.0);
        assert!(log
            .next_event_after(50.0, EventFilter::Severity(Severity::Warning))
            .is_none());
    }

    #[test]
    fn state_changes_leave_out_the_first_value() {
        let log = flight();
        let changes: Vec<(f64, &str)> = log
            .state_changes(Channel::FlightMode)
            .map(|(t, value)| (t, value.label.as_str()))
            .collect();
        assert_eq!(changes, [(30.0, "Waypoints"), (40.0, "GPS")]);
        let next = log.next_state_change_after(Channel::FlightMode, 30.0);
        assert_eq!(next.map(|(t, _)| t), Some(40.0));
        let previous = log.previous_state_change_before(Channel::FlightMode, 30.0);
        assert_eq!(previous, None);
        assert_eq!(log.state_changes(Channel::GimbalMode).count(), 0);
    }
}
