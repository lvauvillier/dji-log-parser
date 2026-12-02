use std::fmt::Write;
use std::path::Path;

use chrono::SecondsFormat;
use dji_log_parser::frame::Frame;
use dji_log_parser::layout::details::Details;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;

use super::track::track_points;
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
            write_file(gpx_path, gpx(frames, &parser.details, &name).as_bytes())?;
        }
        Ok(())
    }
}

/// The GPX document of the frames with a position
fn gpx(frames: &[Frame], details: &Details, name: &str) -> String {
    let mut points = String::new();
    for point in track_points(frames, details) {
        let osd = &point.frame.osd;
        let _ = write!(
            points,
            "      <trkpt lat=\"{:.7}\" lon=\"{:.7}\"><ele>{:.2}</ele>",
            osd.latitude, osd.longitude, point.altitude
        );
        if let Some(time) = point.date_time {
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

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporters::track::tests::frame;

    #[test]
    fn points_have_their_position_altitude_time_and_speed() {
        let frames = [
            frame(0.0, 0.0, 0.0, None),
            frame(48.8566, 2.3522, 0.1, Some("2024-09-08T12:54:46.150Z")),
        ];

        let gpx = gpx(&frames, &Details::default(), "DJIFlightRecord_<1>");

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
        let gpx = gpx(
            &[frame(48.8566, 2.3522, 0.0, None)],
            &Details::default(),
            "log",
        );
        assert!(gpx.contains("<trkpt") && !gpx.contains("<time>"));
    }
}
