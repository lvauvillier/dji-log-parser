use chrono::SecondsFormat;
use dji_log_parser::frame::Frame;
use dji_log_parser::layout::details::Details;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;
use geojson::{Feature, GeoJson, Geometry, GeometryValue, JsonObject, JsonValue, Position};

use super::track::track_points;
use crate::{write_file, Cli, ExportResult, Exporter};

/// Track of the aircraft in a GeoJSON feature: a line of the positions with their altitude, the
/// details of the flight in its properties, and the date and time of each position in
/// `coordTimes`
pub struct GeoJsonExporter;

impl Exporter for GeoJsonExporter {
    fn export(
        &self,
        parser: &DJILog,
        _records: &[Record],
        frames: &[Frame],
        args: &Cli,
    ) -> ExportResult {
        if let Some(geojson_path) = &args.geojson {
            let geojson = geojson(frames, &parser.details)?;
            write_file(geojson_path, geojson.to_string().as_bytes())?;
        }
        Ok(())
    }
}

fn geojson(frames: &[Frame], details: &Details) -> Result<GeoJson, serde_json::Error> {
    let points = track_points(frames, details);

    let coordinates: Vec<Position> = points
        .iter()
        .map(|point| {
            let osd = &point.frame.osd;
            Position::from([osd.longitude, osd.latitude, f64::from(point.altitude)])
        })
        .collect();
    // A line has two positions at least
    let geometry =
        (coordinates.len() >= 2).then(|| Geometry::new(GeometryValue::LineString { coordinates }));

    let mut properties = JsonObject::new();
    let mut insert = |key: &str, value: JsonValue| properties.insert(key.to_owned(), value);
    insert("subStreet", details.sub_street.clone().into());
    insert("street", details.street.clone().into());
    insert("city", details.city.clone().into());
    insert("area", details.area.clone().into());
    insert(
        "startTime",
        (details.start_time.timestamp() != 0)
            .then(|| {
                details
                    .start_time
                    .to_rfc3339_opts(SecondsFormat::Millis, true)
            })
            .into(),
    );
    insert("totalDistance", number(details.total_distance.into()));
    insert("totalTime", number(details.total_time));
    insert("maxHeight", number(details.max_height.into()));
    insert(
        "maxHorizontalSpeed",
        number(details.max_horizontal_speed.into()),
    );
    insert(
        "maxVerticalSpeed",
        number(details.max_vertical_speed.into()),
    );
    insert("captureNum", details.capture_num.into());
    insert("videoTime", details.video_time.into());
    insert("takeOffAltitude", number(details.take_off_altitude.into()));
    insert("productType", serde_json::to_value(details.product_type)?);
    insert("aircraftName", details.aircraft_name.clone().into());
    insert("aircraftSN", details.aircraft_sn.clone().into());
    insert("cameraSN", details.camera_sn.clone().into());
    // Date and time of each position, the convention of the GPX and KML converters
    let coord_times: Option<Vec<JsonValue>> = points
        .iter()
        .map(|point| {
            point
                .date_time
                .map(|time| time.to_rfc3339_opts(SecondsFormat::Millis, true).into())
        })
        .collect();
    if let Some(coord_times) = coord_times.filter(|times| !times.is_empty()) {
        insert("coordTimes", JsonValue::Array(coord_times));
    }

    Ok(GeoJson::Feature(Feature {
        bbox: None,
        geometry,
        id: None,
        properties: Some(properties),
        foreign_members: None,
    }))
}

/// A JSON number, null when it isn't finite
fn number(value: f64) -> JsonValue {
    serde_json::Number::from_f64(value)
        .map(JsonValue::Number)
        .unwrap_or(JsonValue::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporters::track::tests::frame;
    use dji_log_parser::layout::details::ProductType;

    #[test]
    fn line_of_the_positions_with_their_times() {
        let frames = [
            frame(0.0, 0.0, 0.0, None),
            frame(48.8566, 2.3522, 0.1, Some("2024-09-08T12:54:46.150Z")),
            frame(48.8567, 2.3524, 0.2, None),
        ];
        let details = Details {
            start_time: "2024-09-08T12:54:46Z".parse().unwrap(),
            product_type: ProductType::Mini4Pro,
            ..Details::default()
        };

        let GeoJson::Feature(feature) = geojson(&frames, &details).unwrap() else {
            panic!("not a feature");
        };

        let Some(GeometryValue::LineString { coordinates }) =
            feature.geometry.map(|geometry| geometry.value)
        else {
            panic!("not a line");
        };
        // The frame without position is left out
        assert_eq!(coordinates.len(), 2);
        assert_eq!(coordinates[0], Position::from([2.3522, 48.8566, 152.25]));

        let properties = feature.properties.unwrap();
        assert_eq!(properties["productType"], "Mini4Pro");
        assert_eq!(properties["startTime"], "2024-09-08T12:54:46.000Z");
        assert_eq!(
            properties["coordTimes"],
            serde_json::json!(["2024-09-08T12:54:46.150Z", "2024-09-08T12:54:46.250Z"])
        );
    }

    #[test]
    fn no_line_without_two_positions() {
        let GeoJson::Feature(feature) =
            geojson(&[frame(0.0, 0.0, 0.0, None)], &Details::default()).unwrap()
        else {
            panic!("not a feature");
        };
        assert!(feature.geometry.is_none());
        assert!(feature.properties.unwrap()["startTime"].is_null());
    }
}
