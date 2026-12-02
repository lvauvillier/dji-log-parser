//! Points of the track of the aircraft, shared by the GPX and GeoJSON exports.

use chrono::{DateTime, TimeDelta, Utc};
use dji_log_parser::frame::Frame;
use dji_log_parser::layout::details::Details;

/// A frame with a position, its altitude and its date and time
pub(crate) struct TrackPoint<'a> {
    pub frame: &'a Frame,
    /// Altitude above sea level in meters
    pub altitude: f32,
    /// None in the logs without any date
    pub date_time: Option<DateTime<Utc>>,
}

/// The points of the frames with a position: before the GNSS fix, the position is 0 or out of
/// range
pub(crate) fn track_points<'a>(frames: &'a [Frame], details: &Details) -> Vec<TrackPoint<'a>> {
    let clock = Clock::new(frames, details);
    // Before the first Home record, the altitude of the home point isn't known: the frames take
    // the first one
    let first_home_altitude = frames
        .iter()
        .map(|frame| frame.home.altitude)
        .find(|altitude| *altitude != 0.0);
    frames
        .iter()
        .filter(|frame| has_position(frame))
        .map(|frame| TrackPoint {
            frame,
            altitude: altitude(frame, first_home_altitude),
            date_time: clock.date_time(frame),
        })
        .collect()
}

/// Altitude above sea level of a frame, with the first altitude of the home point when its own
/// isn't known yet
fn altitude(frame: &Frame, first_home_altitude: Option<f32>) -> f32 {
    match first_home_altitude {
        Some(home_altitude) if frame.home.altitude == 0.0 => frame.osd.height + home_altitude,
        _ => frame.osd.altitude,
    }
}

fn has_position(frame: &Frame) -> bool {
    let (latitude, longitude) = (frame.osd.latitude, frame.osd.longitude);
    (latitude != 0.0 || longitude != 0.0) && latitude.abs() <= 90.0 && longitude.abs() <= 180.0
}

/// Date and time of the frames: the date of the first frame with one, moved by the time of the
/// frames, so that it never goes back and keeps the period of the frames. Without any date, the
/// start time of the details.
struct Clock {
    /// Date and time of the frame of time 0
    origin: Option<DateTime<Utc>>,
}

impl Clock {
    fn new(frames: &[Frame], details: &Details) -> Self {
        let start_time = (details.start_time.timestamp() != 0).then_some(details.start_time);
        let origin = frames
            .iter()
            .find(|frame| frame.custom.date_time != DateTime::<Utc>::default())
            .map(|frame| frame.custom.date_time - seconds(frame.custom.time))
            .or(start_time);
        Clock { origin }
    }

    fn date_time(&self, frame: &Frame) -> Option<DateTime<Utc>> {
        Some(self.origin? + seconds(frame.custom.time))
    }
}

fn seconds(seconds: f64) -> TimeDelta {
    TimeDelta::milliseconds((seconds * 1000.0).round() as i64)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn frame(
        latitude: f64,
        longitude: f64,
        time: f64,
        date_time: Option<&str>,
    ) -> Frame {
        let mut frame = Frame::default();
        frame.osd.latitude = latitude;
        frame.osd.longitude = longitude;
        frame.osd.height = 2.25;
        frame.home.altitude = 150.0;
        frame.osd.altitude = 152.25;
        frame.osd.x_speed = 3.0;
        frame.osd.y_speed = -4.0;
        frame.custom.time = time;
        if let Some(date_time) = date_time {
            frame.custom.date_time = date_time.parse().unwrap();
        }
        frame
    }

    fn date_times(points: &[TrackPoint]) -> Vec<String> {
        points
            .iter()
            .map(|point| point.date_time.unwrap().to_rfc3339())
            .collect()
    }

    #[test]
    fn points_have_the_date_of_the_first_frame_moved_by_their_time() {
        let frames = [
            frame(0.0, 0.0, 0.0, None),
            frame(48.8566, 2.3522, 0.1, Some("2024-09-08T12:54:46.150Z")),
            // The date of the records can go back, not the time of the frames
            frame(48.8567, 2.3524, 0.2, Some("2024-09-08T12:54:46.140Z")),
        ];

        let points = track_points(&frames, &Details::default());

        // The frame without position is left out
        assert_eq!(
            date_times(&points),
            [
                "2024-09-08T12:54:46.150+00:00",
                "2024-09-08T12:54:46.250+00:00"
            ]
        );
    }

    #[test]
    fn points_without_date_take_the_start_time() {
        let details = Details {
            start_time: "2024-09-08T12:54:46Z".parse().unwrap(),
            ..Details::default()
        };
        let frames = [frame(48.8566, 2.3522, 1.5, None)];

        let points = track_points(&frames, &details);
        assert_eq!(date_times(&points), ["2024-09-08T12:54:47.500+00:00"]);

        let points = track_points(&frames, &Details::default());
        assert!(points[0].date_time.is_none());
    }

    #[test]
    fn points_before_the_home_point_take_its_first_altitude() {
        let mut before_home = frame(48.8566, 2.3522, 0.0, None);
        before_home.home.altitude = 0.0;
        before_home.osd.altitude = before_home.osd.height;
        let frames = [before_home, frame(48.8566, 2.3522, 0.1, None)];

        let points = track_points(&frames, &Details::default());

        assert!(points.iter().all(|point| point.altitude == 152.25));
    }
}
