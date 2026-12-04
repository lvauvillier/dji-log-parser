use serde::Serialize;

use crate::BatteryId;

/// What a log says once rather than over time
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LogMeta {
    pub source: Source,
    pub aircraft: Aircraft,
    pub camera_serial: Option<String>,
    pub remote_serial: Option<String>,
    pub batteries: Vec<BatteryInfo>,
    /// The app that recorded the flight
    pub app: Option<App>,
    /// Address of the flight, as the app wrote it
    pub location: Option<String>,
    /// Totals the app computed, to compare with ours: never used in their place
    pub reported: Option<Reported>,
}

/// Where a flight comes from: an import is done again when its importer changes
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Source {
    /// "DJI flight record", "Litchi CSV"…
    pub format: String,
    /// Version of the format, when the file says it
    pub format_version: Option<String>,
    /// Name and version of the importer, which change when it improves
    pub importer: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Aircraft {
    /// The name the user gave it
    pub name: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BatteryInfo {
    pub id: BatteryId,
    pub serial: Option<String>,
    pub cell_count: Option<u8>,
    pub cycle_count: Option<u32>,
    /// Milliampere-hours
    pub full_capacity: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct App {
    /// "DJI Fly on iOS"…
    pub name: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Reported {
    /// Seconds
    pub duration: Option<f64>,
    /// Meters
    pub distance: Option<f64>,
    /// Meters
    pub max_height: Option<f64>,
    /// Meters per second
    pub max_horizontal_speed: Option<f64>,
    /// Meters per second
    pub max_vertical_speed: Option<f64>,
    pub photos: Option<u32>,
    /// Seconds
    pub video_time: Option<f64>,
}
