//! Phases of a flight, from the states the aircraft reports.

use std::ops::Range;

use serde::Serialize;

use crate::{StateCategory, States, Timeline};

/// Ground shorter than this between two airborne segments is a flicker of the flag, in seconds
const FLICKER: f64 = 1.0;
/// Ground between two airborne segments shorter than this is merged into them, in seconds
const MERGE_GROUND: f64 = 10.0;
/// Airborne segments shorter than this are dropped, in seconds: on the corpus, the raw flag gives
/// blips under 1.5 s at the start or the end of the logs
const MIN_AIRBORNE: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Phase {
    /// On the ground, motors on or off
    Ground,
    /// In the air
    Flight,
    /// In the air, returning home
    ReturnHome,
}

/// Airborne segments, in frame indices (end excluded), cleaned of the blips of the raw flags.
/// None when the log has no way to tell.
pub(crate) fn airborne_segments(
    timeline: &Timeline,
    motors_on: Option<&States>,
    on_ground: Option<&States>,
) -> Option<Vec<Range<usize>>> {
    let frames = timeline.len();
    let airborne: Vec<bool> = match (motors_on, on_ground) {
        (_, None) => return None,
        (motors_on, Some(on_ground)) => (0..frames)
            .map(|i| {
                let motors = motors_on.is_none_or(|m| is_on(m, i));
                motors && !is_on(on_ground, i)
            })
            .collect(),
    };

    let mut raw: Vec<Range<usize>> = Vec::new();
    let mut start = None;
    for (i, air) in airborne.iter().enumerate() {
        match (air, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                raw.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        raw.push(s..frames);
    }

    let t = |i: usize| timeline.t[i.min(frames - 1)];
    let merge = |segments: Vec<Range<usize>>, gap: f64| {
        let mut merged: Vec<Range<usize>> = Vec::new();
        for segment in segments {
            match merged.last_mut() {
                Some(last) if t(segment.start) - t(last.end) < gap => last.end = segment.end,
                _ => merged.push(segment),
            }
        }
        merged
    };
    // Flickers of the flag first, then the blips on the ground, then short stops in the air
    let mut segments = merge(raw, FLICKER);
    segments.retain(|segment| t(segment.end) - t(segment.start) >= MIN_AIRBORNE);
    Some(merge(segments, MERGE_GROUND))
}

/// The phases over the whole log, in seconds
pub(crate) fn phases(
    timeline: &Timeline,
    airborne: &[Range<usize>],
    flight_mode: Option<&States>,
) -> Vec<(Range<f64>, Phase)> {
    let frames = timeline.len();
    if frames == 0 {
        return Vec::new();
    }
    let mut per_frame = vec![Phase::Ground; frames];
    for segment in airborne {
        for (i, phase) in per_frame[segment.clone()].iter_mut().enumerate() {
            let frame = segment.start + i;
            let returning = flight_mode
                .and_then(|modes| modes.at_frame(frame))
                .is_some_and(|mode| mode.category == StateCategory::ReturnHome);
            *phase = if returning {
                Phase::ReturnHome
            } else {
                Phase::Flight
            };
        }
    }

    let mut phases: Vec<(Range<f64>, Phase)> = Vec::new();
    let mut start = 0;
    for i in 1..=frames {
        if i == frames || per_frame[i] != per_frame[start] {
            let end = timeline.t[i.min(frames - 1)];
            // A landing on the last frame leaves a phase of no time
            if end > timeline.t[start] || phases.is_empty() {
                phases.push((timeline.t[start]..end, per_frame[start]));
            }
            start = i;
        }
    }
    phases
}

fn is_on(states: &States, frame: usize) -> bool {
    states
        .at_frame(frame)
        .is_some_and(|value| value.category == StateCategory::On)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StateValue;

    fn timeline(frames: usize) -> Timeline {
        Timeline::new(None, (0..frames).map(|i| i as f64 / 10.0).collect())
    }

    /// States of `frames` frames, on in the given ranges of seconds
    fn on_in(frames: usize, ranges: &[Range<f64>]) -> States {
        States::from_frames((0..frames).map(|i| {
            let t = i as f64 / 10.0;
            StateValue::bool(ranges.iter().any(|r| r.contains(&t)))
        }))
    }

    fn not_in(frames: usize, ranges: &[Range<f64>]) -> States {
        States::from_frames((0..frames).map(|i| {
            let t = i as f64 / 10.0;
            StateValue::bool(!ranges.iter().any(|r| r.contains(&t)))
        }))
    }

    #[test]
    fn blips_are_dropped_and_short_landings_merged() {
        let frames = 1000;
        let timeline = timeline(frames);
        let motors = on_in(frames, &[0.0..100.0]);
        // A blip at the start, a flight with a 3 s touch, a 20 s stop, a second flight
        let on_ground = not_in(frames, &[0.0..0.5, 2.0..30.0, 33.0..50.0, 70.0..90.0]);

        let segments = airborne_segments(&timeline, Some(&motors), Some(&on_ground)).unwrap();

        assert_eq!(segments, [20..500, 700..900]);
    }

    #[test]
    fn no_phases_without_on_ground() {
        let timeline = timeline(10);
        assert!(airborne_segments(&timeline, None, None).is_none());
    }

    #[test]
    fn phases_cover_the_log() {
        let timeline = timeline(100);
        let airborne: Vec<Range<usize>> = std::iter::once(20..80).collect();
        let phases = phases(&timeline, &airborne, None);
        let kinds: Vec<Phase> = phases.iter().map(|(_, p)| *p).collect();
        assert_eq!(kinds, [Phase::Ground, Phase::Flight, Phase::Ground]);
        assert_eq!(phases[0].0.start, 0.0);
        assert_eq!(phases[1].0, 2.0..8.0);
        assert_eq!(phases[2].0.end, 9.9);
    }
}
