//! Time of the frames, in seconds since the first frame.
//!
//! The time of a frame is its flight time, in tenths of a second: each frame has its own flight
//! time, the OSD records that share one are merged in the same frame. Logs without flight time
//! (A2 flight controller) use the date of the Custom records instead.

use chrono::{DateTime, Utc};

use super::Frame;

/// The clock goes back further when it restarts, in seconds: smaller backward jumps are records
/// written out of order
const RESTART: f64 = 10.0;
/// Period of the OSD records of most logs, in seconds, used after a restart of the clock
const DEFAULT_PERIOD: f64 = 0.1;

/// Sets the time of the frames, one after the other
#[derive(Default)]
pub(super) struct FrameTimer {
    /// Whether a frame had a flight time
    has_fly_time: bool,
    /// Date of the first frame with a date
    first_date_time: Option<DateTime<Utc>>,
    /// Clock of the last frame, in seconds
    clock: f64,
    /// Difference between the time and the clock, which changes when the clock restarts
    offset: Option<f64>,
    /// Time of the last frame
    last_time: Option<f64>,
}

impl FrameTimer {
    pub(super) fn set_time(&mut self, frame: &mut Frame) {
        let clock = self.clock(frame);
        self.clock = clock;
        let offset = match (self.offset, self.last_time) {
            (Some(offset), Some(last_time)) if clock + offset < last_time - RESTART => {
                last_time + DEFAULT_PERIOD - clock
            }
            (Some(offset), _) => offset,
            (None, _) => -clock,
        };
        self.offset = Some(offset);

        let mut time = ((clock + offset) * 1000.0).round() / 1000.0;
        // Records written out of order: the time waits for the clock
        if let Some(last_time) = self.last_time {
            time = time.max(last_time);
        }
        self.last_time = Some(time);
        frame.custom.time = time;
    }

    /// Clock of a frame in seconds: its flight time, or its date in logs without flight time
    fn clock(&mut self, frame: &Frame) -> f64 {
        // The flight time is in tenths of a second, the f32 is rounded to them
        let fly_time = (f64::from(frame.osd.fly_time) * 10.0).round() / 10.0;
        self.has_fly_time |= fly_time > 0.0;
        if self.has_fly_time {
            fly_time
        } else if frame.custom.date_time == DateTime::<Utc>::default() {
            // No Custom record yet
            self.clock
        } else {
            let first_date_time = *self.first_date_time.get_or_insert(frame.custom.date_time);
            (frame.custom.date_time - first_date_time).num_milliseconds() as f64 / 1000.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    fn times(frames: impl IntoIterator<Item = Frame>) -> Vec<f64> {
        let mut timer = FrameTimer::default();
        frames
            .into_iter()
            .map(|mut frame| {
                timer.set_time(&mut frame);
                frame.custom.time
            })
            .collect()
    }

    fn frame(fly_time: f32) -> Frame {
        let mut frame = Frame::default();
        frame.osd.fly_time = fly_time;
        frame
    }

    fn assert_times(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len(), "{actual:?}");
        for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (actual - expected).abs() < 1e-9,
                "frame {index}: {actual} instead of {expected}"
            );
        }
    }

    #[test]
    fn time_is_the_flight_time() {
        let fly_times: Vec<f32> = (0..50).map(|i| i as f32 / 10.0 + 12.3).collect();
        let expected: Vec<f64> = (0..50).map(|i| i as f64 / 10.0).collect();
        assert_times(&times(fly_times.into_iter().map(frame)), &expected);
    }

    #[test]
    fn gaps_are_kept() {
        let fly_times = [0.1, 0.2, 0.3, 3.3, 3.4, 3.5];
        assert_times(
            &times(fly_times.into_iter().map(frame)),
            &[0.0, 0.1, 0.2, 3.2, 3.3, 3.4],
        );
    }

    #[test]
    fn time_never_goes_back() {
        // Records out of order, then a restart of the clock
        let fly_times = [11.0, 11.1, 11.2, 11.3, 11.2, 11.4, 10.5, 11.5, 0.2, 0.3];
        assert_times(
            &times(fly_times.into_iter().map(frame)),
            &[0.0, 0.1, 0.2, 0.3, 0.3, 0.4, 0.4, 0.5, 0.6, 0.7],
        );
    }

    #[test]
    fn time_of_the_frames_without_flight_time_is_their_date() {
        let start = DateTime::<Utc>::default() + TimeDelta::days(10_000);
        let mut frames = vec![frame(0.0)];
        frames.extend([0, 202, 405, 607, 709].map(|milliseconds| {
            let mut frame = frame(0.0);
            frame.custom.date_time = start + TimeDelta::milliseconds(milliseconds);
            frame
        }));
        assert_times(&times(frames), &[0.0, 0.0, 0.202, 0.405, 0.607, 0.709]);
    }
}
