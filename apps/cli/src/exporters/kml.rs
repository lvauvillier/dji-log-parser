use dji_log_parser::frame::Frame;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;
use flight_model::FlightLog;
use kml::types::{AltitudeMode, Coord, Geometry, LineString, Placemark};
use kml::{Kml, KmlDocument, KmlVersion, KmlWriter};
use std::collections::HashMap;

use crate::{write_file, Cli, ExportResult, Exporter};

pub struct KmlExporter;

impl Exporter for KmlExporter {
    fn export(
        &self,
        parser: &DJILog,
        _records: &[Record],
        _frames: &[Frame],
        flight: &FlightLog,
        args: &Cli,
    ) -> ExportResult {
        if let Some(kml_path) = &args.kml {
            let coords = flight
                .track()
                .iter()
                .map(|point| Coord {
                    x: point.longitude,
                    y: point.latitude,
                    z: Some(point.altitude.unwrap_or(0.0)),
                })
                .collect();

            let mut document_attrs = HashMap::new();
            document_attrs.insert(
                "xmlns".to_owned(),
                "http://www.opengis.net/kml/2.2".to_owned(),
            );
            document_attrs.insert(
                "xmlns:gx".to_owned(),
                "http://www.google.com/kml/ext/2.2".to_owned(),
            );
            document_attrs.insert(
                "xmlns:kml".to_owned(),
                "http://www.opengis.net/kml/2.2".to_owned(),
            );
            document_attrs.insert(
                "xmlns:atom".to_owned(),
                "http://www.w3.org/2005/Atom".to_owned(),
            );

            let document = KmlDocument::<f64> {
                version: KmlVersion::V22,
                attrs: document_attrs,
                elements: vec![Kml::Placemark(Placemark {
                    name: Some(parser.details.aircraft_name.to_string()),
                    geometry: Some(Geometry::LineString(LineString {
                        coords,
                        altitude_mode: AltitudeMode::Absolute,
                        ..LineString::default()
                    })),
                    ..Placemark::default()
                })],
            };

            let kml = Kml::KmlDocument(document);

            let mut buf = Vec::new();
            let mut writer = KmlWriter::from_writer(&mut buf);
            writer.write(&kml)?;

            write_file(kml_path, &buf)?;
        }
        Ok(())
    }
}
