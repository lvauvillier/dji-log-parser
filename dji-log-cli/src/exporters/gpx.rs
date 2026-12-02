use std::fmt::Write;
use std::path::Path;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use dji_log_parser::frame::Frame;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;

use crate::{write_file, Cli, ExportResult, Exporter};

/// Track of the aircraft in GPX 1.1, with the date and time of each point, and its speed in the
/// Garmin extension: read by the photo geotagging, video overlay and mapping tools
pub struct GpxExporter;

impl Exporter for GpxExporter {
    fn export(
        &self,
        parser: &DJILog,
        _records: &[Record],
        frames: &[Frame],
        args: &Cli,
    ) -> ExportResult {
        if let Some(gpx_path) = &args.gpx {
            let name = Path::new(&args.filepath)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let start_time =
                (parser.details.start_time.timestamp() != 0).then_some(parser.details.start_time);
            write_file(gpx_path, gpx(frames, &name, start_time).as_bytes())?;
        }
        Ok(())
    }
}

/// The GPX document of the frames with a position
fn gpx(frames: &[Frame], name: &str, start_time: Option<DateTime<Utc>>) -> String {
    let clock = Clock::new(frames, start_time);
    // Before the first Home record, the altitude of the home point isn't known: the frames take
    // the first one
    let first_home_altitude = frames
        .iter()
        .map(|frame| frame.home.altitude)
        .find(|altitude| *altitude != 0.0);
    let mut points = String::new();
    for frame in frames.iter().filter(|frame| has_position(frame)) {
        let osd = &frame.osd;
        let _ = write!(
            points,
            "      <trkpt lat=\"{:.7}\" lon=\"{:.7}\"><ele>{:.2}</ele>",
            osd.latitude,
            osd.longitude,
            altitude(frame, first_home_altitude)
        );
        if let Some(time) = clock.date_time(frame) {
            let _ = write!(
                points,
                "<time>{}</time>",
                time.to_rfc3339_opts(SecondsFormat::Millis, true)
            );
        }
        // Speed over the ground, in the Garmin extension: GPX 1.1 has no speed
        let _ = write!(
            points,
            "<extensions><gpxtpx:TrackPointExtension><gpxtpx:speed>{:.2}</gpxtpx:speed>\
             </gpxtpx:TrackPointExtension></extensions>",
            osd.x_speed.hypot(osd.y_speed)
        );
        points.push_str("</trkpt>\n");
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <gpx version=\"1.1\" creator=\"dji-log\" xmlns=\"http://www.topografix.com/GPX/1/1\" \
         xmlns:gpxtpx=\"http://www.garmin.com/xmlschemas/TrackPointExtension/v2\">\n\
         \x20 <trk>\n\
         \x20   <name>{}</name>\n\
         \x20   <trkseg>\n\
         {points}\
         \x20   </trkseg>\n\
         \x20 </trk>\n\
         </gpx>\n",
        escape(name)
    )
}

/// Altitude above sea level of a frame, with the first altitude of the home point when its own
/// isn't known yet
fn altitude(frame: &Frame, first_home_altitude: Option<f32>) -> f32 {
    match first_home_altitude {
        Some(home_altitude) if frame.home.altitude == 0.0 => frame.osd.height + home_altitude,
        _ => frame.osd.altitude,
    }
}

/// Before the GNSS fix, the position is 0 or out of range
fn has_position(frame: &Frame) -> bool {
    let (latitude, longitude) = (frame.osd.latitude, frame.osd.longitude);
    (latitude != 0.0 || longitude != 0.0) && latitude.abs() <= 90.0 && longitude.abs() <= 180.0
}

/// Date and time of the frames: the date of the first frame with one, moved by the time of the
/// frames, so that it never goes back and keeps the period of the frames
struct Clock {
    /// Date and time of the frame of time 0
    origin: Option<DateTime<Utc>>,
}

impl Clock {
    fn new(frames: &[Frame], start_time: Option<DateTime<Utc>>) -> Self {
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

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(latitude: f64, longitude: f64, time: f64, date_time: Option<&str>) -> Frame {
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

    #[test]
    fn points_have_the_date_of_the_first_frame_moved_by_their_time() {
        let frames = [
            frame(0.0, 0.0, 0.0, None),
            frame(48.8566, 2.3522, 0.1, Some("2024-09-08T12:54:46.150Z")),
            // The date of the records can go back, not the time of the frames
            frame(48.8567, 2.3524, 0.2, Some("2024-09-08T12:54:46.140Z")),
        ];

        let gpx = gpx(&frames, "DJIFlightRecord_<1>", None);

        assert!(gpx.contains("<name>DJIFlightRecord_&lt;1&gt;</name>"));
        // The frame without position is left out
        assert_eq!(gpx.matches("<trkpt").count(), 2);
        assert!(gpx.contains(
            "<trkpt lat=\"48.8566000\" lon=\"2.3522000\"><ele>152.25</ele>\
             <time>2024-09-08T12:54:46.150Z</time><extensions><gpxtpx:TrackPointExtension>\
             <gpxtpx:speed>5.00</gpxtpx:speed></gpxtpx:TrackPointExtension></extensions></trkpt>"
        ));
        assert!(gpx.contains("<time>2024-09-08T12:54:46.250Z</time>"));
    }

    #[test]
    fn points_before_the_home_point_take_its_first_altitude() {
        let mut before_home = frame(48.8566, 2.3522, 0.0, None);
        before_home.home.altitude = 0.0;
        before_home.osd.altitude = before_home.osd.height;
        let frames = [before_home, frame(48.8566, 2.3522, 0.1, None)];

        assert_eq!(
            gpx(&frames, "log", None)
                .matches("<ele>152.25</ele>")
                .count(),
            2
        );
    }

    #[test]
    fn points_have_no_time_without_date() {
        let gpx = gpx(&[frame(48.8566, 2.3522, 0.0, None)], "log", None);
        assert!(gpx.contains("<trkpt") && !gpx.contains("<time>"));
    }
}
