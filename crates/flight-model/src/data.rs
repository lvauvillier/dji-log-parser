//! How channels are stored: sampled series, states and events.

use serde::Serialize;

/// The values of a sampled channel, one per frame. Missing values are NaN.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Series {
    F32(Vec<f32>),
    /// For latitudes and longitudes, whose precision needs more than a `f32`
    F64(Vec<f64>),
}

impl Series {
    pub fn len(&self) -> usize {
        match self {
            Series::F32(values) => values.len(),
            Series::F64(values) => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value of a frame, NaN when missing or out of range
    pub fn get(&self, i: usize) -> f64 {
        match self {
            Series::F32(values) => values.get(i).map_or(f64::NAN, |v| f64::from(*v)),
            Series::F64(values) => values.get(i).copied().unwrap_or(f64::NAN),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = f64> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    pub fn as_f32(&self) -> Option<&[f32]> {
        match self {
            Series::F32(values) => Some(values),
            Series::F64(_) => None,
        }
    }

    pub fn as_f64(&self) -> Option<&[f64]> {
        match self {
            Series::F64(values) => Some(values),
            Series::F32(_) => None,
        }
    }

    /// Whether at least one value isn't missing
    pub fn has_values(&self) -> bool {
        self.iter().any(|v| !v.is_nan())
    }
}

/// A value of a state channel
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct StateValue {
    /// Text shown to people, the format's own name when there's no better one
    pub label: String,
    pub category: StateCategory,
    /// The format's own code, when it has one
    pub code: Option<i64>,
}

impl StateValue {
    pub fn new(label: impl Into<String>, category: StateCategory) -> Self {
        StateValue {
            label: label.into(),
            category,
            code: None,
        }
    }

    pub fn with_code(mut self, code: i64) -> Self {
        self.code = Some(code);
        self
    }

    pub fn bool(on: bool) -> Self {
        if on {
            StateValue::new("On", StateCategory::On)
        } else {
            StateValue::new("Off", StateCategory::Off)
        }
    }
}

/// A generic category of a state value, that applies to any drone: colors and phases depend on
/// it, not on the format's own values
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum StateCategory {
    On,
    Off,
    /// Flight modes
    Manual,
    Attitude,
    Positioning,
    /// Faster than positioning, with less protection
    Sport,
    Intelligent,
    Takeoff,
    Landing,
    ReturnHome,
    /// Anything else, or unknown
    Other,
}

/// The changes of a state channel
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct States {
    /// Frame where the value starts, and its index in `values`
    pub transitions: Vec<(u32, u16)>,
    pub values: Vec<StateValue>,
}

impl States {
    /// The transitions of one value per frame
    pub fn from_frames(values: impl IntoIterator<Item = StateValue>) -> Self {
        let mut states = States::default();
        let mut last: Option<u16> = None;
        for (frame, value) in values.into_iter().enumerate() {
            let index = match states.values.iter().position(|v| *v == value) {
                Some(index) => index as u16,
                None => {
                    states.values.push(value);
                    (states.values.len() - 1) as u16
                }
            };
            if last != Some(index) {
                states.transitions.push((frame as u32, index));
                last = Some(index);
            }
        }
        states
    }

    /// The value at a frame: the last change at or before it
    pub fn at_frame(&self, frame: usize) -> Option<&StateValue> {
        let i = self
            .transitions
            .partition_point(|(start, _)| *start as usize <= frame)
            .checked_sub(1)?;
        self.values.get(self.transitions[i].1 as usize)
    }

    /// The runs of the same value: first frame, end frame (excluded), value
    pub fn runs(&self, frames: usize) -> impl Iterator<Item = (usize, usize, &StateValue)> {
        self.transitions
            .iter()
            .enumerate()
            .map(move |(i, (start, value))| {
                let end = self
                    .transitions
                    .get(i + 1)
                    .map_or(frames, |(next, _)| *next as usize);
                (*start as usize, end, &self.values[*value as usize])
            })
    }

    /// Whether the value is ever something else than the first one
    pub fn changes(&self) -> bool {
        self.transitions.len() > 1
    }
}

/// An instant of the flight
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    /// Seconds since the first frame
    pub t: f64,
    pub kind: EventKind,
    pub severity: Severity,
    /// The app's text, for tips and warnings
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum EventKind {
    Tip,
    Warning,
    Photo,
    VideoStart,
    VideoStop,
    Takeoff,
    Landing,
    LowBattery,
    CriticalBattery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Severity {
    Info,
    Caution,
    Warning,
    Critical,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(label: &str) -> StateValue {
        StateValue::new(label, StateCategory::Other)
    }

    #[test]
    fn states_keep_only_the_changes() {
        let states = States::from_frames(["A", "A", "B", "B", "A"].map(mode));

        assert_eq!(states.transitions, [(0, 0), (2, 1), (4, 0)]);
        assert_eq!(states.values.len(), 2);
        assert_eq!(states.at_frame(3).unwrap().label, "B");
        assert_eq!(states.at_frame(9).unwrap().label, "A");
        let runs: Vec<_> = states
            .runs(5)
            .map(|(a, b, v)| (a, b, v.label.clone()))
            .collect();
        assert_eq!(
            runs,
            [(0, 2, "A".into()), (2, 4, "B".into()), (4, 5, "A".into())]
        );
    }

    #[test]
    fn missing_values_read_as_nan() {
        let series = Series::F32(vec![1.0, f32::NAN]);
        assert_eq!(series.get(0), 1.0);
        assert!(series.get(1).is_nan() && series.get(5).is_nan());
        assert!(series.has_values() && !Series::F32(vec![f32::NAN]).has_values());
    }
}
