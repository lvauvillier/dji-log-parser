use flight_model::FlightLog;
use std::fmt::Write;
use std::path::Path;

use chrono::SecondsFormat;
use dji_log_parser::frame::Frame;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;

use crate::{write_file, Cli, ExportResult, Exporter};
use flight_model::{Axis, Channel};

/// Track of the aircraft in GPX 1.1, with the date and time of each point, and its speed in the
/// Garmin extension: read by the photo geotagging, video overlay and mapping tools
pub struct GpxExporter;

impl Exporter for GpxExporter {
    fn export(
        &self,
        _parser: &DJILog,
        _records: &[Record],
        _frames: &[Frame],
        flight: &FlightLog,
        args: &Cli,
    ) -> ExportResult {
        if let Some(gpx_path) = &args.gpx {
            let name = Path::new(&args.filepath)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            write_file(gpx_path, gpx(flight, &name).as_bytes())?;
        }
        Ok(())
    }
}

/// The GPX document of the positions of the flight
fn gpx(flight: &FlightLog, name: &str) -> String {
    let velocity = |axis| flight.series(Channel::Velocity(axis));
    let (north, east) = (velocity(Axis::North), velocity(Axis::East));
    let mut points = String::new();
    for point in flight.track() {
        let _ = write!(
            points,
            "      <trkpt lat=\"{:.7}\" lon=\"{:.7}\"><ele>{:.2}</ele>",
            point.latitude,
            point.longitude,
            point.altitude.unwrap_or(0.0) as f32
        );
        if let Some(time) = flight.timeline.date_time(point.t) {
            let _ = write!(
                points,
                "<time>{}</time>",
                time.to_rfc3339_opts(SecondsFormat::Millis, true)
            );
        }
        // Speed over the ground, in the Garmin extension: GPX 1.1 has no speed
        let speed = |series: Option<&flight_model::Series>| {
            series.map_or(0.0, |series| series.get(point.frame) as f32)
        };
        let _ = write!(
            points,
            "<extensions><gpxtpx:TrackPointExtension><gpxtpx:speed>{:.2}</gpxtpx:speed>\
             </gpxtpx:TrackPointExtension></extensions>",
            speed(north).hypot(speed(east))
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

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporters::tests::flight;

    #[test]
    fn points_have_their_position_altitude_time_and_speed() {
        let flight = flight(
            &[(0.0, 0.0, 0.0), (48.8566, 2.3522, 0.1)],
            Some("2024-09-08T12:54:46.050Z"),
        );

        let gpx = gpx(&flight, "DJIFlightRecord_<1>");

        assert!(gpx.contains("<name>DJIFlightRecord_&lt;1&gt;</name>"));
        assert_eq!(gpx.matches("<trkpt").count(), 1);
        assert!(gpx.contains(
            "<trkpt lat=\"48.8566000\" lon=\"2.3522000\"><ele>152.25</ele>\
             <time>2024-09-08T12:54:46.150Z</time><extensions><gpxtpx:TrackPointExtension>\
             <gpxtpx:speed>5.00</gpxtpx:speed></gpxtpx:TrackPointExtension></extensions></trkpt>"
        ));
    }

    #[test]
    fn points_have_no_time_without_date() {
        let gpx = gpx(&flight(&[(48.8566, 2.3522, 0.0)], None), "log");
        assert!(gpx.contains("<trkpt") && !gpx.contains("<time>"));
    }
}
