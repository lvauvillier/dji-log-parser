use std::ops::Range;

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

/// A gap is longer than this many usual frame intervals
const GAP_FACTOR: f64 = 3.0;

/// The time axis that all frame channels share
#[derive(Debug, Clone, Default, Serialize)]
pub struct Timeline {
    /// Date and time of the first frame, none in the logs without any date
    pub start: Option<DateTime<Utc>>,
    /// Seconds since the first frame: never goes back
    pub t: Vec<f64>,
    /// Frames around missing records: `gap.start` is the last frame before the gap, `gap.end`
    /// the first after it
    pub gaps: Vec<Range<usize>>,
}

impl Timeline {
    /// A timeline from the times of the frames, which must not go back
    pub fn new(start: Option<DateTime<Utc>>, t: Vec<f64>) -> Self {
        debug_assert!(t.windows(2).all(|w| w[1] >= w[0]), "time goes back");
        let gaps = gaps(&t);
        Timeline { start, t, gaps }
    }

    pub fn len(&self) -> usize {
        self.t.len()
    }

    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    /// Seconds from the first to the last frame
    pub fn duration(&self) -> f64 {
        match (self.t.first(), self.t.last()) {
            (Some(first), Some(last)) => last - first,
            _ => 0.0,
        }
    }

    /// Date and time of a time of the timeline
    pub fn date_time(&self, t: f64) -> Option<DateTime<Utc>> {
        Some(self.start? + TimeDelta::milliseconds((t * 1000.0).round() as i64))
    }

    /// Index of the last frame at or before `t`, none before the first frame
    pub fn frame_at(&self, t: f64) -> Option<usize> {
        self.t.partition_point(|&time| time <= t).checked_sub(1)
    }

    /// Whether frames `i` and `i + 1` are on both sides of a gap
    pub fn is_gap(&self, i: usize) -> bool {
        self.gaps.iter().any(|gap| gap.start == i)
    }
}

/// Intervals between frames longer than a few usual intervals
fn gaps(t: &[f64]) -> Vec<Range<usize>> {
    let mut intervals: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    if intervals.is_empty() {
        return Vec::new();
    }
    intervals.sort_by(f64::total_cmp);
    let usual = intervals[intervals.len() / 2];
    if usual <= 0.0 {
        return Vec::new();
    }
    t.windows(2)
        .enumerate()
        .filter(|(_, w)| w[1] - w[0] > usual * GAP_FACTOR)
        .map(|(i, _)| i..i + 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_are_the_intervals_much_longer_than_the_usual_one() {
        let timeline = Timeline::new(None, vec![0.0, 0.1, 0.2, 0.3, 1.5, 1.6, 1.7]);
        assert_eq!(timeline.gaps.len(), 1);
        assert_eq!(timeline.gaps[0], 3..4);
        assert!(timeline.is_gap(3) && !timeline.is_gap(2));
    }

    #[test]
    fn frame_at_is_the_last_frame_at_or_before() {
        let timeline = Timeline::new(None, vec![0.0, 0.1, 0.2]);
        assert_eq!(timeline.frame_at(-1.0), None);
        assert_eq!(timeline.frame_at(0.0), Some(0));
        assert_eq!(timeline.frame_at(0.15), Some(1));
        assert_eq!(timeline.frame_at(9.0), Some(2));
    }
}
