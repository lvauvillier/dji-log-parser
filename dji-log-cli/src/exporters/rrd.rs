use std::collections::BTreeMap;
use std::fmt::Debug;

use dji_log_parser::frame::Frame;
use dji_log_parser::record::gimbal::GimbalMode;
use dji_log_parser::record::osd::{FlightAction, FlightMode, GoHomeStatus, WindDirection};
use dji_log_parser::record::rc_display_field::RCModeSwitch;
use dji_log_parser::record::rtk_difference::RtkSolution;
use dji_log_parser::record::smart_battery_group::SmartBatteryGroup;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;
use rerun::blueprint::components::PanelState;
use rerun::blueprint::{
    Blueprint, BlueprintPanel, ContainerLike, Grid, Horizontal, MapView, SelectionPanel,
    Spatial2DView, Spatial3DView, StateTimelineView, Tabs, TextDocumentView, TextLogView,
    TimePanel, TimeSeriesView, Vertical,
};
use rerun::components::Radius;
use rerun::components::{FillMode, RotationQuat};
use rerun::{
    Arrows3D, Boxes3D, Color, EncodedImage, GeoLineStrings, GeoPoints, LineStrips2D, LineStrips3D,
    Pinhole, Points2D, Points3D, Quaternion, RecordingStream, RecordingStreamBuilder, Scalars,
    SeriesLines, StateChange, StateConfiguration, TextDocument, TextLog, TextLogLevel, TimeColumn,
    Transform3D, TransformAxes3D, ViewCoordinates,
};

use crate::{Cli, ExportResult, Exporter};

const APPLICATION_ID: &str = "dji-log";

/// Timeline of the flight time of the frames
const FLIGHT_TIME: &str = "flight_time";
/// Timeline of the date and time of the frames
const TIME: &str = "time";

/// The colors of the recording, from a palette validated for colorblind readers, each with a
/// single meaning in all the views: blue for the aircraft and the normal flight, orange for the
/// automatic actions, aqua for the assisted modes, the status colors for the warnings, the
/// failures and the motors on, gray for the idle states, and a light gray for the camera. The
/// altitude has its own gradient, without these colors. The steps are those of a dark
/// surface, except for the markers of the map, on a light surface.
mod palette {
    /// Categorical colors, in their order for the series of a plot
    pub const SERIES: [[u8; 3]; 8] = [BLUE, ORANGE, AQUA, YELLOW, MAGENTA, GREEN, VIOLET, RED];
    pub const BLUE: [u8; 3] = [57, 135, 229];
    pub const ORANGE: [u8; 3] = [217, 89, 38];
    pub const AQUA: [u8; 3] = [25, 158, 112];
    pub const YELLOW: [u8; 3] = [201, 133, 0];
    pub const MAGENTA: [u8; 3] = [213, 81, 129];
    pub const GREEN: [u8; 3] = [12, 163, 12];
    pub const VIOLET: [u8; 3] = [144, 133, 233];
    pub const RED: [u8; 3] = [230, 103, 103];

    /// Status colors, reserved to their meaning
    pub const GOOD: [u8; 3] = [12, 163, 12];
    pub const WARNING: [u8; 3] = [250, 178, 25];
    pub const CRITICAL: [u8; 3] = [208, 59, 59];

    /// Idle states and muted marks
    pub const NEUTRAL: [u8; 3] = [137, 135, 129];
    /// Texts drawn in the views
    pub const TEXT: [u8; 3] = [195, 194, 183];

    /// Steps of the light surface, for the markers of the map
    pub const MAP_BLUE: [u8; 3] = [42, 120, 214];
    pub const MAP_AQUA: [u8; 3] = [27, 175, 122];
    pub const MAP_GREEN: [u8; 3] = [0, 131, 0];

    /// The camera: its cones, its photos and its recordings, in a light gray outside the colors of
    /// the altitude, and in a dark gray on the light map
    pub const CAMERA: [u8; 3] = [225, 225, 225];
    pub const MAP_CAMERA: [u8; 3] = [70, 70, 70];
}

const AIRCRAFT_COLOR: [u8; 3] = palette::MAP_BLUE;
const HOME_COLOR: [u8; 3] = palette::MAP_AQUA;
const PILOT_COLOR: [u8; 3] = palette::MAP_GREEN;

/// Writes the frames to a Rerun recording: an .rrd file, or a Rerun viewer spawned from the
/// `rerun` executable of the PATH
pub struct RrdExporter;

impl Exporter for RrdExporter {
    fn export(
        &self,
        parser: &DJILog,
        records: &[Record],
        frames: &[Frame],
        args: &Cli,
    ) -> ExportResult {
        if let Some(path) = &args.rrd {
            let rec = RecordingStreamBuilder::new(APPLICATION_ID)
                .save(path)
                .map_err(|error| format!("unable to write {path}: {error}"))?;
            log_flight(&rec, parser, records, frames)?;
            rec.flush_blocking()?;
        }
        if args.rerun {
            let rec = RecordingStreamBuilder::new(APPLICATION_ID)
                .spawn()
                .map_err(|error| format!("unable to start the Rerun viewer: {error}"))?;
            log_flight(&rec, parser, records, frames)?;
            rec.flush_blocking()?;
        }
        Ok(())
    }
}

/// Logs the details and the frames of a log, with the layout of the views
fn log_flight(
    rec: &RecordingStream,
    parser: &DJILog,
    records: &[Record],
    frames: &[Frame],
) -> ExportResult {
    let details = &parser.details;
    rec.send_recording_name(format!(
        "{} {}",
        details.aircraft_name,
        details.start_time.format("%Y-%m-%d %H:%M:%S")
    ))?;
    let photos = photos(parser, records, frames);
    let has_rtk = frames.iter().any(has_rtk);
    blueprint(has_two_batteries(frames), !photos.is_empty(), has_rtk)
        .send(rec, Default::default())?;

    rec.log_static(
        "details",
        &TextDocument::from_markdown(details_markdown(parser, records, frames)),
    )?;

    log_map(rec, frames)?;
    log_plots(rec, frames)?;
    log_states(rec, frames)?;
    log_events(rec, frames)?;
    log_sticks(rec, frames)?;
    log_world(rec, frames)?;
    log_photos(rec, frames, &photos)?;
    log_videos(rec, frames)?;
    Ok(())
}

/// Summary of the log, in markdown
fn details_markdown(parser: &DJILog, records: &[Record], frames: &[Frame]) -> String {
    let details = &parser.details;
    // The serial numbers of the frames, complete, else those of the details, which can be cut
    let serial = |serial: fn(&Frame) -> &Option<String>, fallback: &String| {
        frames
            .iter()
            .rev()
            .find_map(|frame| serial(frame).clone().filter(|serial| !serial.is_empty()))
            .unwrap_or_else(|| fallback.clone())
    };
    let battery1_sn = serial(|frame| &frame.serial.battery1, &details.battery_sn);
    let battery2_sn = serial(|frame| &frame.serial.battery2, &String::new());
    let battery_rows = match battery2_sn.is_empty() {
        true => vec![("Battery serial number", battery1_sn)],
        false => vec![
            ("Battery 1 serial number", battery1_sn),
            ("Battery 2 serial number", battery2_sn),
        ],
    };
    let rows = [
        ("Aircraft", details.aircraft_name.clone()),
        ("Product", format!("{:?}", details.product_type)),
        (
            "Aircraft serial number",
            serial(|frame| &frame.serial.aircraft, &details.aircraft_sn),
        ),
        (
            "Camera serial number",
            serial(|frame| &frame.serial.camera1, &details.camera_sn),
        ),
        (
            "Remote controller serial number",
            serial(|frame| &frame.serial.remote_controller, &details.rc_sn),
        ),
    ];
    let rows_after_batteries = [
        (
            "App",
            format!("{:?} {}", details.app_platform, details.app_version),
        ),
        ("Log version", parser.version.to_string()),
        ("Start time", details.start_time.to_rfc3339()),
        ("Total time", format!("{:.1} s", details.total_time)),
        ("Total distance", format!("{:.0} m", details.total_distance)),
        ("Max height", format!("{:.1} m", details.max_height)),
        (
            "Max horizontal speed",
            format!("{:.1} m/s", details.max_horizontal_speed),
        ),
        (
            "Max vertical speed",
            format!("{:.1} m/s", details.max_vertical_speed),
        ),
        ("Photos", details.capture_num.to_string()),
        ("Video time", video_time(parser, frames)),
        (
            "Place",
            [
                &details.sub_street,
                &details.street,
                &details.city,
                &details.area,
            ]
            .into_iter()
            // Without address, the app writes its loading message
            .filter(|part| !part.is_empty() && part.as_str() != "Map Loading")
            .fold(Vec::<&String>::new(), |mut parts, part| {
                if !parts.contains(&part) {
                    parts.push(part);
                }
                parts
            })
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", "),
        ),
    ];

    let named = |(name, value): (&str, String)| (name.to_string(), value);
    let rows = rows
        .into_iter()
        .chain(battery_rows)
        .map(named)
        .chain(battery_static_rows(records))
        .chain(firmware_rows(frames).into_iter().map(named))
        .chain(rows_after_batteries.into_iter().map(named));
    let mut markdown = format!("# {}\n\n| | |\n|---|---|\n", details.aircraft_name);
    for (name, value) in rows.filter(|(_, value)| !value.is_empty()) {
        markdown.push_str(&format!("| {name} | {value} |\n"));
    }
    markdown
}

/// The time recorded in video: from the frames when they have the recordings, else from the
/// details in the logs before version 13, whose video time has another meaning since
fn video_time(parser: &DJILog, frames: &[Frame]) -> String {
    let has_flight_time = frames.iter().any(|frame| frame.osd.fly_time > 0.0);
    let recorded: f64 = (1..frames.len())
        .filter(|row| frames[row - 1].camera.is_video)
        .map(|row| {
            flight_time(frames, row, has_flight_time)
                - flight_time(frames, row - 1, has_flight_time)
        })
        .sum();
    match (recorded > 0.0, parser.version < 13) {
        (true, _) => format!("{recorded:.0} s"),
        (false, true) if parser.details.video_time > 0 => {
            format!("{} s", parser.details.video_time)
        }
        _ => String::new(),
    }
}

/// The firmware versions of the components, the last ones of the frames: numbered when the aircraft
/// has two of a component
fn firmware_rows(frames: &[Frame]) -> Vec<(&'static str, String)> {
    let version = |version: fn(&Frame) -> &Option<String>| {
        frames
            .iter()
            .rev()
            .find_map(|frame| version(frame).clone().filter(|version| !version.is_empty()))
            .unwrap_or_default()
    };
    let pair = |first: (&'static str, &'static str, String), second: (&'static str, String)| {
        let (single_name, first_name, first_version) = first;
        let (second_name, second_version) = second;
        match second_version.is_empty() {
            true => vec![(single_name, first_version)],
            false => vec![(first_name, first_version), (second_name, second_version)],
        }
    };
    [
        vec![
            ("Aircraft firmware", version(|f| &f.firmware.aircraft)),
            (
                "Remote controller firmware",
                version(|f| &f.firmware.remote_controller),
            ),
        ],
        pair(
            (
                "Battery firmware",
                "Battery 1 firmware",
                version(|f| &f.firmware.battery1),
            ),
            ("Battery 2 firmware", version(|f| &f.firmware.battery2)),
        ),
        pair(
            (
                "Camera firmware",
                "Camera 1 firmware",
                version(|f| &f.firmware.camera1),
            ),
            ("Camera 2 firmware", version(|f| &f.firmware.camera2)),
        ),
        pair(
            (
                "Gimbal firmware",
                "Gimbal 1 firmware",
                version(|f| &f.firmware.gimbal1),
            ),
            ("Gimbal 2 firmware", version(|f| &f.firmware.gimbal2)),
        ),
    ]
    .concat()
}

/// The model, cells, capacity, cycles, production date and health of each battery, from the last
/// static record of the battery: "Battery" for the index 0 of the drones with one battery,
/// "Battery 1" and "Battery 2" for the drones with two batteries
fn battery_static_rows(records: &[Record]) -> Vec<(String, String)> {
    let mut batteries = BTreeMap::new();
    for record in records {
        if let Record::SmartBatteryGroup(SmartBatteryGroup::SmartBatteryStatic(battery)) = record {
            batteries.insert(battery.index, battery);
        }
    }
    let text = |value: &str| value.trim_matches(char::from(0)).trim().to_string();
    batteries
        .into_iter()
        .flat_map(|(index, battery)| {
            let name = match index {
                0 => "Battery".to_string(),
                index => format!("Battery {index}"),
            };
            [
                ("model", text(&battery.model)),
                ("cell manufacturer", text(&battery.manufacturer)),
                (
                    "designed capacity",
                    match battery.designed_capacity {
                        0 => String::new(),
                        capacity => format!("{capacity} mAh"),
                    },
                ),
                ("cycles", battery.loop_times.to_string()),
                (
                    "production date",
                    battery
                        .production_date
                        .map(|date| date.to_string())
                        .unwrap_or_default(),
                ),
                // 0 when not known, in the logs of DJI Fly
                (
                    "health",
                    match battery.battery_life {
                        0 => String::new(),
                        life => format!("{life} %"),
                    },
                ),
            ]
            .map(|(field, value)| (format!("{name} {field}"), value))
        })
        .collect()
}

/// Positions of the aircraft, its home point and the pilot, and the track of the flight
fn log_map(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    let aircraft = |frame: &Frame| position(frame.osd.latitude, frame.osd.longitude);
    let track: Vec<[f64; 2]> = frames.iter().filter_map(aircraft).collect();
    let heights: Vec<([f64; 2], f32)> = frames
        .iter()
        .filter_map(|frame| Some((aircraft(frame)?, frame.osd.height)))
        .collect();
    let (strips, colors) = height_strips(&heights);
    rec.log_static(
        "map/flight",
        &GeoLineStrings::from_lat_lon(strips)
            .with_radii([Radius::new_ui_points(2.0)])
            .with_colors(colors),
    )?;

    // The aircraft is a child of the track to be drawn over it: the map draws the lines in the
    // order of the entities
    log_aircraft_arrow(rec, frames, &track)?;
    // A dot in the arrow, of a fixed size on the screen: the arrow, in meters, is too small to be
    // seen when the map shows more than the track
    send_positions(
        rec,
        "map/flight/aircraft/dot",
        frames,
        aircraft,
        AIRCRAFT_COLOR,
        3.0,
    )?;
    send_positions(
        rec,
        "map/home",
        frames,
        |frame| position(frame.home.latitude, frame.home.longitude),
        HOME_COLOR,
        6.0,
    )?;
    send_positions(
        rec,
        "map/pilot",
        frames,
        |frame| position(frame.app.latitude?, frame.app.longitude?),
        PILOT_COLOR,
        6.0,
    )
}

/// The aircraft on the map: an arrow pointing to its heading, in meters, sized from the extent of
/// the flight
fn log_aircraft_arrow(rec: &RecordingStream, frames: &[Frame], track: &[[f64; 2]]) -> ExportResult {
    let Some(size) = arrow_size(track) else {
        return Ok(());
    };
    let (rows, arrows): (Vec<_>, Vec<_>) = frames
        .iter()
        .enumerate()
        .filter_map(|(row, frame)| {
            let [latitude, longitude] = position(frame.osd.latitude, frame.osd.longitude)?;
            Some((row, arrow(latitude, longitude, frame.osd.yaw.into(), size)))
        })
        .unzip();
    if rows.is_empty() {
        return Ok(());
    }

    let [red, green, blue] = AIRCRAFT_COLOR;
    rec.log_static(
        "map/flight/aircraft",
        &GeoLineStrings::update_fields()
            .with_radii([Radius::new_ui_points(2.0)])
            .with_colors([Color::from_rgb(red, green, blue)]),
    )?;
    rec.send_columns(
        "map/flight/aircraft",
        time_columns(frames, &rows),
        GeoLineStrings::update_fields()
            .with_line_strings(arrows)
            .columns_of_unit_batches()?,
    )?;
    Ok(())
}

/// Length of the arrow in meters: a 12th of the extent of the track, from 4 to 50 meters
fn arrow_size(track: &[[f64; 2]]) -> Option<f64> {
    let [first_latitude, first_longitude] = *track.first()?;
    let (mut south, mut north, mut west, mut east) = (
        first_latitude,
        first_latitude,
        first_longitude,
        first_longitude,
    );
    for [latitude, longitude] in track {
        south = south.min(*latitude);
        north = north.max(*latitude);
        west = west.min(*longitude);
        east = east.max(*longitude);
    }
    let height = (north - south) * METERS_PER_DEGREE;
    let width = (east - west) * METERS_PER_DEGREE * first_latitude.to_radians().cos();
    Some((height.hypot(width) / 12.0).clamp(4.0, 50.0))
}

/// Meters per degree of latitude
const METERS_PER_DEGREE: f64 = 111_320.0;

/// An arrow at a position, pointing to a heading in degrees clockwise from the north, as an
/// outline in latitude and longitude
fn arrow(latitude: f64, longitude: f64, heading: f64, size: f64) -> Vec<[f64; 2]> {
    // The arrow pointing to the north, centered on the position, in meters east and north
    const SHAPE: [(f64, f64); 5] = [
        (0.0, 0.6),
        (0.4, -0.4),
        (0.0, -0.2),
        (-0.4, -0.4),
        (0.0, 0.6),
    ];
    let (sin, cos) = heading.to_radians().sin_cos();
    let meters_per_degree_of_longitude = METERS_PER_DEGREE * latitude.to_radians().cos();
    SHAPE
        .iter()
        .map(|(east, north)| {
            let (east, north) = (east * size, north * size);
            // Clockwise rotation, from the north to the heading
            let east_rotated = east * cos + north * sin;
            let north_rotated = north * cos - east * sin;
            [
                latitude + north_rotated / METERS_PER_DEGREE,
                longitude + east_rotated / meters_per_degree_of_longitude,
            ]
        })
        .collect()
}

/// The flight in 3D, in meters east, north and up from the home point: the track and its shadow
/// on the ground, and the aircraft with its attitude, drawn with simple shapes and sized from the
/// extent of the flight to be seen
fn log_world(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    let track: Vec<[f64; 2]> = frames
        .iter()
        .filter_map(|frame| position(frame.osd.latitude, frame.osd.longitude))
        .collect();
    let (Some(size), Some(origin)) = (arrow_size(&track), world_origin(frames)) else {
        return Ok(());
    };
    let (rows, points): (Vec<_>, Vec<_>) = frames
        .iter()
        .enumerate()
        .filter_map(|(row, frame)| {
            let position = position(frame.osd.latitude, frame.osd.longitude)?;
            let [east, north] = local(origin, position);
            Some((row, [east, north, frame.osd.height]))
        })
        .unzip();

    rec.log_static("world", &ViewCoordinates::RIGHT_HAND_Z_UP())?;
    let heights: Vec<([f32; 3], f32)> = points.iter().map(|point| (*point, point[2])).collect();
    let (strips, colors) = height_strips(&heights);
    rec.log_static(
        "world/track",
        &LineStrips3D::new(strips)
            .with_radii([Radius::new_ui_points(2.0)])
            .with_colors(colors),
    )?;
    rec.log_static(
        "world/shadow",
        &LineStrips3D::new([points
            .iter()
            .map(|[east, north, _]| [*east, *north, 0.0])
            .collect::<Vec<_>>()])
        .with_radii([Radius::new_ui_points(1.0)])
        .with_colors([Color::from_unmultiplied_rgba(150, 150, 150, 120)]),
    )?;
    rec.log_static(
        "world/home",
        &Points3D::new([[0.0, 0.0, 0.0]])
            .with_radii([Radius::new_ui_points(6.0)])
            .with_colors([color(palette::AQUA)])
            .with_labels(["Home"])
            .with_show_labels(true),
    )?;
    log_aircraft_model(rec, size as f32)?;

    rec.send_columns(
        "world/aircraft",
        time_columns(frames, &rows),
        Transform3D::update_fields()
            .with_many_translation(points.iter().copied())
            .with_many_quaternion(
                rows.iter()
                    .map(|row| attitude(&frames[*row]))
                    .map(|xyzw| RotationQuat(Quaternion::from_xyzw(xyzw))),
            )
            .columns_of_unit_batches()?,
    )?;

    rec.log_static(
        "world/plumb_line",
        &LineStrips3D::update_fields()
            .with_radii([Radius::new_ui_points(1.0)])
            .with_colors([Color::from_unmultiplied_rgba(200, 200, 200, 150)]),
    )?;
    rec.send_columns(
        "world/plumb_line",
        time_columns(frames, &rows),
        LineStrips3D::update_fields()
            .with_strips(
                points
                    .iter()
                    .map(|[east, north, up]| [[*east, *north, *up], [*east, *north, 0.0]]),
            )
            .columns_of_unit_batches()?,
    )?;

    // The camera, at the aircraft, in the direction of the gimbal
    rec.send_columns(
        "world/camera",
        time_columns(frames, &rows),
        Transform3D::update_fields()
            .with_many_translation(points.iter().copied())
            .with_many_quaternion(
                rows.iter()
                    .map(|row| camera_rotation(&frames[*row]))
                    .map(|xyzw| RotationQuat(Quaternion::from_xyzw(xyzw))),
            )
            .columns_of_unit_batches()?,
    )?;
    let focal = 16.0 / 2.0 / (CAMERA_FIELD_OF_VIEW / 2.0).to_radians().tan();
    rec.log_static(
        "world/camera/view",
        &Pinhole::from_focal_length_and_resolution([focal, focal], [16.0, 9.0])
            .with_image_plane_distance(size as f32)
            .with_color(color(palette::CAMERA)),
    )?;

    // Without the axes Rerun draws at the transforms: they would hide the drone and its camera
    for entity in ["world/aircraft", "world/camera", "world/camera/view"] {
        rec.log_static(entity, &TransformAxes3D::new(0.0))?;
    }

    log_obstacles(rec, frames, &rows, size as f32)
}

/// An obstacle sensor: its axis in the body of the aircraft (x right, y forward, z up) and its
/// distance in a frame
type Sensor = ([f32; 3], fn(&Frame) -> Option<f32>);

const SENSORS: [Sensor; 6] = [
    ([0.0, 1.0, 0.0], |f| f.vision.front_distance),
    ([0.0, -1.0, 0.0], |f| f.vision.back_distance),
    ([1.0, 0.0, 0.0], |f| f.vision.right_distance),
    ([-1.0, 0.0, 0.0], |f| f.vision.left_distance),
    ([0.0, 0.0, 1.0], |f| f.vision.top_distance),
    ([0.0, 0.0, -1.0], |f| f.vision.bottom_distance),
];

/// Distance beyond which an obstacle isn't drawn, in meters: the sensors write their range, 60 or
/// 99 m, without obstacle
const OBSTACLE_RANGE: f32 = 40.0;

/// The obstacles detected around the aircraft, as arrows from the drawn aircraft in their
/// direction, labeled with their distance and in the color of their danger: red under 5 m, yellow
/// under 15 m, gray beyond. The arrows are at the scale of the drawn aircraft, enlarged to be seen:
/// at their distance, the obstacles would be inside it.
fn log_obstacles(
    rec: &RecordingStream,
    frames: &[Frame],
    rows: &[usize],
    size: f32,
) -> ExportResult {
    let has_obstacles = rows.iter().any(|row| {
        SENSORS
            .iter()
            .any(|(_, distance)| distance(&frames[*row]).is_some())
    });
    if !has_obstacles {
        return Ok(());
    }
    let mut lengths = Vec::new();
    let mut origins = Vec::new();
    let mut vectors = Vec::new();
    let mut colors = Vec::new();
    let mut labels = Vec::new();
    for row in rows {
        let detected: Vec<([f32; 3], f32)> = SENSORS
            .iter()
            .filter_map(|(axis, distance)| {
                let distance = distance(&frames[*row])?;
                (distance > 0.0 && distance < OBSTACLE_RANGE).then_some((*axis, distance))
            })
            .collect();
        lengths.push(detected.len());
        for (axis, distance) in detected {
            origins.push(axis.map(|value| value * size * 0.6));
            vectors.push(axis.map(|value| value * size * 0.5));
            labels.push(format!("{distance:.1} m"));
            colors.push(color(match distance {
                distance if distance < 5.0 => palette::CRITICAL,
                distance if distance < 15.0 => palette::WARNING,
                _ => palette::NEUTRAL,
            }));
        }
    }
    rec.log_static(
        "world/aircraft/obstacles",
        &Arrows3D::update_fields()
            .with_radii([Radius::new_ui_points(3.0)])
            .with_show_labels(true),
    )?;
    rec.send_columns(
        "world/aircraft/obstacles",
        time_columns(frames, rows),
        Arrows3D::update_fields()
            .with_origins(origins)
            .with_vectors(vectors)
            .with_colors(colors)
            .with_labels(labels)
            .columns(lengths)?,
    )?;
    Ok(())
}

/// The parts of the flight recorded in video: the rows of their frames with a position
fn video_segments(frames: &[Frame]) -> Vec<Vec<usize>> {
    let mut segments: Vec<Vec<usize>> = Vec::new();
    let mut is_recording = false;
    for (row, frame) in frames.iter().enumerate() {
        let has_position = position(frame.osd.latitude, frame.osd.longitude).is_some();
        if frame.camera.is_video && !is_recording {
            segments.push(Vec::new());
        }
        is_recording = frame.camera.is_video;
        if is_recording && has_position {
            if let Some(segment) = segments.last_mut() {
                segment.push(row);
            }
        }
    }
    segments.retain(|segment| segment.len() > 1);
    segments
}

/// The parts of the flight recorded in video, on the map and in 3D: a mark at their start and
/// end, labeled in 3D with their number and duration. The track keeps the colors of the altitude.
fn log_videos(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    let segments = video_segments(frames);
    let Some(origin) = world_origin(frames) else {
        return Ok(());
    };
    if segments.is_empty() {
        return Ok(());
    }
    let lat_lon = |row: usize| {
        let frame = &frames[row];
        [frame.osd.latitude, frame.osd.longitude]
    };
    let point = |row: usize| {
        let [east, north] = local(origin, lat_lon(row));
        [east, north, frames[row].osd.height]
    };

    let ends: Vec<usize> = segments
        .iter()
        .flat_map(|segment| [segment[0], segment[segment.len() - 1]])
        .collect();
    rec.log_static(
        "map/video",
        &GeoPoints::from_lat_lon(ends.iter().map(|row| lat_lon(*row)))
            .with_radii([Radius::new_ui_points(5.0)])
            .with_colors([color(palette::MAP_CAMERA)]),
    )?;

    let has_flight_time = frames.iter().any(|frame| frame.osd.fly_time > 0.0);
    let labels = segments.iter().enumerate().flat_map(|(index, segment)| {
        let [start, end] = [segment[0], segment[segment.len() - 1]]
            .map(|row| flight_time(frames, row, has_flight_time));
        let seconds = (end - start).round() as u64;
        [
            format!("REC {} · {}m {:02}s", index + 1, seconds / 60, seconds % 60),
            String::new(),
        ]
    });
    rec.log_static(
        "world/video",
        &Points3D::new(ends.iter().map(|row| point(*row)))
            .with_radii([Radius::new_ui_points(5.0)])
            .with_colors([color(palette::CAMERA)])
            .with_labels(labels.collect::<Vec<_>>())
            .with_show_labels(true),
    )?;
    Ok(())
}

/// The origin of the 3D scene: the first known home point, else the first known position
fn world_origin(frames: &[Frame]) -> Option<[f64; 2]> {
    let home = frames
        .iter()
        .find_map(|frame| position(frame.home.latitude, frame.home.longitude));
    home.or_else(|| {
        frames
            .iter()
            .find_map(|frame| position(frame.osd.latitude, frame.osd.longitude))
    })
}

/// A position in meters east and north of an origin
fn local(
    [origin_latitude, origin_longitude]: [f64; 2],
    [latitude, longitude]: [f64; 2],
) -> [f32; 2] {
    let east =
        (longitude - origin_longitude) * METERS_PER_DEGREE * origin_latitude.to_radians().cos();
    let north = (latitude - origin_latitude) * METERS_PER_DEGREE;
    [east as f32, north as f32]
}

/// The attitude of the aircraft, as a quaternion (x, y, z, w) from its body axes (x right,
/// y forward, z up) to east, north and up: the yaw, clockwise from the north, then the pitch, nose
/// up, then the roll, right side down
fn attitude(frame: &Frame) -> [f32; 4] {
    orientation(frame.osd.yaw, frame.osd.pitch, frame.osd.roll)
}

/// An orientation from its yaw, clockwise from the north, its pitch and its roll in degrees, as a
/// quaternion (x, y, z, w) from the axes x right, y forward, z up to east, north and up
fn orientation(yaw: f32, pitch: f32, roll: f32) -> [f32; 4] {
    let half = |degrees: f32| (degrees.to_radians() / 2.0).sin_cos();
    let (yaw_sin, yaw_cos) = half(-yaw);
    let (pitch_sin, pitch_cos) = half(pitch);
    let (roll_sin, roll_cos) = half(roll);
    let yaw = [0.0, 0.0, yaw_sin, yaw_cos];
    let pitch = [pitch_sin, 0.0, 0.0, pitch_cos];
    let roll = [0.0, roll_sin, 0.0, roll_cos];
    multiply(multiply(yaw, pitch), roll)
}

/// The rotation of the camera, in the direction of the gimbal, whose yaw is relative to the north:
/// the axes of the camera (x right, y down, z forward) turned to those of the gimbal (x right,
/// y forward, z up), then to east, north and up
fn camera_rotation(frame: &Frame) -> [f32; 4] {
    let gimbal = &frame.gimbal;
    let half_turn = std::f32::consts::FRAC_1_SQRT_2;
    let camera_to_gimbal = [-half_turn, 0.0, 0.0, half_turn];
    multiply(
        orientation(gimbal.yaw, gimbal.pitch, gimbal.roll),
        camera_to_gimbal,
    )
}

/// Product of two quaternions (x, y, z, w)
fn multiply([ax, ay, az, aw]: [f32; 4], [bx, by, bz, bw]: [f32; 4]) -> [f32; 4] {
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// A quadcopter seen from above, in its body axes: a body, four arms with their rotors, and an
/// arrow to the front
fn log_aircraft_model(rec: &RecordingStream, size: f32) -> ExportResult {
    let arm = size * 0.35;
    let rotor = size * 0.2;
    let gray = Color::from_rgb(220, 220, 220);
    let rotors = [[arm, arm], [-arm, arm], [-arm, -arm], [arm, -arm]];

    rec.log_static(
        "world/aircraft/body",
        &Boxes3D::from_half_sizes([[size * 0.12, size * 0.2, size * 0.06]])
            .with_colors([gray])
            .with_fill_mode(FillMode::Solid),
    )?;
    rec.log_static(
        "world/aircraft/arms",
        &LineStrips3D::new(rotors.map(|[x, y]| [[0.0, 0.0, 0.0], [x, y, 0.0]]))
            .with_radii([Radius::new_scene_units(size * 0.02)])
            .with_colors([gray]),
    )?;
    rec.log_static(
        "world/aircraft/rotors",
        &LineStrips3D::new(rotors.map(|[x, y]| {
            (0..=24)
                .map(|step| {
                    let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                    [
                        x + rotor * angle.cos(),
                        y + rotor * angle.sin(),
                        size * 0.03,
                    ]
                })
                .collect::<Vec<_>>()
        }))
        .with_radii([Radius::new_scene_units(size * 0.015)])
        // The front rotors in the blue of the aircraft
        .with_colors([color(palette::BLUE), color(palette::BLUE), gray, gray]),
    )?;
    rec.log_static(
        "world/aircraft/front",
        &Arrows3D::from_vectors([[0.0, size * 0.6, 0.0]])
            .with_radii([Radius::new_scene_units(size * 0.03)])
            .with_colors([color(palette::BLUE)]),
    )?;
    Ok(())
}

/// Colors of the heights, from the lowest to the highest, with their position in the gradient:
/// the "plasma" palette from 25 to 80 %, without its darkest blues, hard to see in the 3D view on
/// its black background, nor its yellows, hard to see on the map
const HEIGHT_COLORS: [(f32, [u8; 3]); 4] = [
    (0.0, [126, 3, 168]),
    (0.27, [177, 42, 144]),
    (0.64, [225, 100, 98]),
    (1.0, [252, 166, 54]),
];

/// Number of colors of the height gradient
const HEIGHT_LEVELS: usize = 24;

/// The color of a height, from 0 for the lowest of the flight to 1 for the highest
fn height_color(level: f32) -> Color {
    let level = level.clamp(0.0, 1.0);
    let index = HEIGHT_COLORS
        .windows(2)
        .position(|pair| level <= pair[1].0)
        .unwrap_or(HEIGHT_COLORS.len() - 2);
    let [(from_level, from), (to_level, to)] = [HEIGHT_COLORS[index], HEIGHT_COLORS[index + 1]];
    let fraction = (level - from_level) / (to_level - from_level);
    let channel = |i: usize| {
        (f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * fraction).round() as u8
    };
    Color::from_rgb(channel(0), channel(1), channel(2))
}

/// A track split into strips colored by their height: a line has a single color, so each segment
/// takes the color of its height, and the consecutive segments of the same color make a strip
fn height_strips<P: Copy>(points: &[(P, f32)]) -> (Vec<Vec<P>>, Vec<Color>) {
    let (lowest, highest) = points
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), (_, height)| {
            (low.min(*height), high.max(*height))
        });
    let range = highest - lowest;
    let level = |height: f32| match range > 0.0 {
        true => ((height - lowest) / range * (HEIGHT_LEVELS - 1) as f32).round() as usize,
        false => 0,
    };

    let mut strips: Vec<(usize, Vec<P>)> = Vec::new();
    for pair in points.windows(2) {
        let [(from, from_height), (to, to_height)] = [pair[0], pair[1]];
        let segment_level = level((from_height + to_height) / 2.0);
        match strips.last_mut() {
            Some((last_level, strip)) if *last_level == segment_level => strip.push(to),
            _ => strips.push((segment_level, vec![from, to])),
        }
    }
    strips
        .into_iter()
        .map(|(level, strip)| {
            let color = height_color(level as f32 / (HEIGHT_LEVELS - 1) as f32);
            (strip, color)
        })
        .unzip()
}

/// A position in latitude and longitude, `None` when not known
fn position(latitude: f64, longitude: f64) -> Option<[f64; 2]> {
    let is_known = (latitude.abs() > 1e-4 || longitude.abs() > 1e-4)
        && latitude.abs() <= 90.0
        && longitude.abs() <= 180.0;
    is_known.then_some([latitude, longitude])
}

/// Logs the changes of a position
fn send_positions(
    rec: &RecordingStream,
    entity: &str,
    frames: &[Frame],
    position: impl Fn(&Frame) -> Option<[f64; 2]>,
    [red, green, blue]: [u8; 3],
    radius: f32,
) -> ExportResult {
    // A position that becomes unknown keeps its last known value
    let (rows, positions): (Vec<_>, Vec<_>) = {
        let (rows, positions) = changes(frames, position);
        rows.into_iter()
            .zip(positions)
            .filter_map(|(row, position)| Some((row, position?)))
            .unzip()
    };
    if rows.is_empty() {
        return Ok(());
    }
    rec.log_static(
        entity,
        &GeoPoints::update_fields()
            .with_radii([Radius::new_ui_points(radius)])
            .with_colors([Color::from_rgb(red, green, blue)]),
    )?;
    rec.send_columns(
        entity,
        time_columns(frames, &rows),
        GeoPoints::update_fields()
            .with_positions(positions)
            .columns_of_unit_batches()?,
    )?;
    Ok(())
}

/// A plotted value: its entity, its name in the plot, and its value in a frame
type Plot = (&'static str, &'static str, fn(&Frame) -> Option<f64>);

const PLOTS: &[Plot] = &[
    ("height/height", "Height (m)", |f| Some(f.osd.height.into())),
    ("height/vps_height", "VPS height (m)", |f| {
        Some(f.osd.vps_height.into())
    }),
    // The heights set in the app, 0 before they are known
    ("height/go_home_height", "Return home height (m)", |f| {
        (f.home.go_home_height > 0).then(|| f.home.go_home_height.into())
    }),
    ("height/height_limit", "Height limit (m)", |f| {
        (f.home.height_limit > 0.0).then(|| f.home.height_limit.into())
    }),
    ("altitude", "Altitude (m)", |f| Some(f.osd.altitude.into())),
    ("speed/horizontal", "Horizontal (m/s)", |f| {
        Some(f.osd.h_speed.into())
    }),
    ("speed/vertical", "Vertical (m/s)", |f| {
        Some(f.osd.z_speed.into())
    }),
    ("speed/wind", "Wind (m/s)", |f| {
        f.osd.wind_speed.map(f64::from)
    }),
    ("distance/home", "Distance to home (m)", |f| {
        Some(f.home.distance.into())
    }),
    ("distance/mileage", "Distance flown (m)", |f| {
        Some(f.osd.mileage.into())
    }),
    ("attitude/pitch", "Pitch (°)", |f| Some(f.osd.pitch.into())),
    ("attitude/roll", "Roll (°)", |f| Some(f.osd.roll.into())),
    ("attitude/yaw", "Yaw (°)", |f| Some(f.osd.yaw.into())),
    ("gimbal/pitch", "Pitch (°)", |f| {
        Some(f.gimbal.pitch.into())
    }),
    ("gimbal/roll", "Roll (°)", |f| Some(f.gimbal.roll.into())),
    ("gimbal/yaw", "Yaw (°)", |f| Some(f.gimbal.yaw.into())),
    ("battery/charge_level", "Charge level (%)", |f| {
        Some(f.battery.charge_level.into())
    }),
    ("battery/voltage", "Voltage (V)", |f| {
        Some(f.battery.voltage.into())
    }),
    ("battery/current", "Current (A)", |f| {
        Some(f.battery.current.into())
    }),
    ("battery/temperature", "Temperature (°C)", |f| {
        Some(f.battery.temperature.into())
    }),
    // The battery levels that trigger the return home and the landing, 0 before they are known
    (
        "battery/charge_level/go_home",
        "Return home level (%)",
        |f| {
            f.battery
                .go_home_battery
                .filter(|level| *level > 0)
                .map(f64::from)
        },
    ),
    ("battery/charge_level/landing", "Landing level (%)", |f| {
        f.battery
            .land_battery
            .filter(|level| *level > 0)
            .map(f64::from)
    }),
    // The flight time left, and the times needed to return home and to land
    ("battery/time/flight", "Flight time left (s)", |f| {
        f.battery.useful_time.map(f64::from)
    }),
    ("battery/time/go_home", "Time to return home (s)", |f| {
        f.battery.go_home_time.map(f64::from)
    }),
    ("battery/time/landing", "Time to land (s)", |f| {
        f.battery.land_time.map(f64::from)
    }),
    // Remaining capacity, 0 in the logs without it
    ("battery/capacity", "Capacity (mAh)", |f| {
        (f.battery.current_capacity > 0).then(|| f.battery.current_capacity.into())
    }),
    // The batteries of the drones with two batteries, beside their total
    ("battery/charge_level/1", "Battery 1 (%)", |f| {
        f.battery1.charge_level.map(f64::from)
    }),
    ("battery/charge_level/2", "Battery 2 (%)", |f| {
        f.battery2.charge_level.map(f64::from)
    }),
    ("battery/voltage/1", "Battery 1 (V)", |f| {
        f.battery1.voltage.map(f64::from)
    }),
    ("battery/voltage/2", "Battery 2 (V)", |f| {
        f.battery2.voltage.map(f64::from)
    }),
    ("battery/current/1", "Battery 1 (A)", |f| {
        f.battery1.current.map(f64::from)
    }),
    ("battery/current/2", "Battery 2 (A)", |f| {
        f.battery2.current.map(f64::from)
    }),
    ("battery/temperature/1", "Battery 1 (°C)", |f| {
        f.battery1.temperature.map(f64::from)
    }),
    ("battery/temperature/2", "Battery 2 (°C)", |f| {
        f.battery2.temperature.map(f64::from)
    }),
    ("battery/capacity/1", "Battery 1 (mAh)", |f| {
        f.battery1.current_capacity.map(f64::from)
    }),
    ("battery/capacity/2", "Battery 2 (mAh)", |f| {
        f.battery2.current_capacity.map(f64::from)
    }),
    ("signal/downlink", "Downlink (%)", |f| {
        f.rc.downlink_signal.map(f64::from)
    }),
    ("signal/uplink", "Uplink (%)", |f| {
        f.rc.uplink_signal.map(f64::from)
    }),
    ("gps/satellites", "Satellites", |f| {
        Some(f.osd.gps_num.into())
    }),
    ("gps/level", "Signal level", |f| {
        Some(f.osd.gps_level.into())
    }),
    // The RTK positioning of enterprise drones, while it has a solution
    ("gps/rtk_satellites", "RTK satellites", |f| {
        has_rtk(f).then(|| f.rtk.satellites.map(f64::from))?
    }),
    ("rtk/latitude", "Latitude deviation (m)", |f| {
        has_rtk(f).then(|| f.rtk.std_latitude.map(f64::from))?
    }),
    ("rtk/longitude", "Longitude deviation (m)", |f| {
        has_rtk(f).then(|| f.rtk.std_longitude.map(f64::from))?
    }),
    ("rtk/altitude", "Altitude deviation (m)", |f| {
        has_rtk(f).then(|| f.rtk.std_altitude.map(f64::from))?
    }),
    // The distances of the obstacles detected by the sensors, cut between the detections
    ("obstacles/front", "Front (m)", |f| {
        obstacle(f.vision.front_distance)
    }),
    ("obstacles/back", "Back (m)", |f| {
        obstacle(f.vision.back_distance)
    }),
    ("obstacles/right", "Right (m)", |f| {
        obstacle(f.vision.right_distance)
    }),
    ("obstacles/left", "Left (m)", |f| {
        obstacle(f.vision.left_distance)
    }),
    ("obstacles/top", "Top (m)", |f| {
        obstacle(f.vision.top_distance)
    }),
    ("obstacles/bottom", "Bottom (m)", |f| {
        obstacle(f.vision.bottom_distance)
    }),
    // The distances of danger of the arrows of the obstacles in 3D, when a sensor measures
    ("obstacles/danger", "Danger (5 m)", |f| {
        has_obstacle_sensor(f).then_some(5.0)
    }),
    ("obstacles/caution", "Caution (15 m)", |f| {
        has_obstacle_sensor(f).then_some(15.0)
    }),
];

/// Whether the aircraft has two batteries, with values for each of them
fn has_two_batteries(frames: &[Frame]) -> bool {
    frames
        .iter()
        .any(|frame| frame.battery2.charge_level.is_some())
}

/// The distance of an obstacle detected by a sensor, else NaN to cut its curve between the
/// detections: a sensor writes its range, 60 or 99 m, without obstacle, and 0 is doubtful
fn obstacle(distance: Option<f32>) -> Option<f64> {
    let distance = distance?;
    Some(match distance > 0.0 && distance < OBSTACLE_RANGE {
        true => distance.into(),
        false => f64::NAN,
    })
}

/// Whether the RTK positioning has a solution in a frame
fn has_rtk(frame: &Frame) -> bool {
    frame
        .rtk
        .solution
        .is_some_and(|solution| solution != RtkSolution::None)
}

/// Whether an obstacle sensor measures in a frame
fn has_obstacle_sensor(frame: &Frame) -> bool {
    SENSORS
        .iter()
        .any(|(_, distance)| distance(frame).is_some())
}

/// Values of the frames, plotted over time
fn log_plots(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    let has_two_batteries = has_two_batteries(frames);
    let has_obstacles = frames.iter().any(|frame| {
        SENSORS
            .iter()
            .any(|(_, distance)| obstacle(distance(frame)).is_some_and(f64::is_finite))
    });
    for (entity, name, value) in PLOTS {
        // With two batteries, the values of all the batteries are their total, beside them
        let is_battery_total = entity.starts_with("battery/") && entity.matches('/').count() == 1;
        let name = match (has_two_batteries && is_battery_total, name.find('(')) {
            (true, Some(unit)) => format!("Total {}", &name[unit..]),
            _ => name.to_string(),
        };
        let (rows, values): (Vec<_>, Vec<_>) = frames
            .iter()
            .enumerate()
            .filter_map(|(row, frame)| Some((row, value(frame)?)))
            .unzip();
        // Without value, or without obstacle detected
        let is_threshold = matches!(*entity, "obstacles/danger" | "obstacles/caution");
        if values.iter().all(|value| !value.is_finite()) || (is_threshold && !has_obstacles) {
            continue;
        }
        // The height limit, far above the flight, would flatten the heights: shown on demand
        let is_visible = *entity != "height/height_limit";
        rec.log_static(
            *entity,
            &SeriesLines::new()
                .with_names([name])
                .with_colors([color(series_color(entity))])
                .with_visible_series([is_visible]),
        )?;
        rec.send_columns(
            *entity,
            time_columns(frames, &rows),
            Scalars::new(values).columns_of_unit_batches()?,
        )?;
    }
    log_cell_voltages(rec, frames)
}

/// The color of a plotted value: the categorical colors in the order of the series of its plot
fn series_color(entity: &str) -> [u8; 3] {
    // The thresholds and limits, in the colors of their meaning
    match entity {
        "battery/charge_level/go_home" => return palette::WARNING,
        "battery/charge_level/landing" => return palette::CRITICAL,
        "height/go_home_height" => return palette::NEUTRAL,
        "height/height_limit" => return palette::CRITICAL,
        "battery/time/go_home" => return palette::ORANGE,
        "battery/time/landing" => return palette::AQUA,
        _ => {}
    }
    match entity {
        "rtk/altitude" => return palette::AQUA,
        "obstacles/danger" => return palette::CRITICAL,
        "obstacles/caution" => return palette::WARNING,
        _ => {}
    }
    // The obstacle sensors in the order of the categorical colors
    if let Some(sensor) = entity.strip_prefix("obstacles/") {
        let sensors = ["front", "back", "right", "left", "top", "bottom"];
        let index = sensors.iter().position(|name| *name == sensor);
        return palette::SERIES[index.unwrap_or_default()];
    }
    match entity.rsplit('/').next().unwrap_or_default() {
        "vps_height" | "vertical" | "mileage" | "roll" | "uplink" | "level" | "longitude" | "1" => {
            palette::ORANGE
        }
        "wind" | "yaw" | "rtk_satellites" | "2" => palette::AQUA,
        _ => palette::BLUE,
    }
}

/// Voltages of the battery cells, one series per cell: on the drones with two batteries, the
/// cells of each battery, shown in the tab of the battery
fn log_cell_voltages(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    if !has_two_batteries(frames) {
        return send_cells(rec, frames, "battery/cells", "Cell", |frame| {
            Some(&frame.battery.cell_voltages)
        });
    }
    send_cells(rec, frames, "battery/cells/1", "Battery 1 cell", |frame| {
        frame.battery1.cell_voltages.as_ref()
    })?;
    send_cells(rec, frames, "battery/cells/2", "Battery 2 cell", |frame| {
        frame.battery2.cell_voltages.as_ref()
    })
}

/// Logs cell voltages, with the names of the cells, in the categorical colors
fn send_cells(
    rec: &RecordingStream,
    frames: &[Frame],
    entity: &str,
    name: &str,
    cells: impl Fn(&Frame) -> Option<&Vec<f32>>,
) -> ExportResult {
    let mut rows = Vec::new();
    let mut lengths = Vec::new();
    let mut voltages = Vec::new();
    for (row, frame) in frames.iter().enumerate() {
        let Some(cells) = cells(frame) else {
            continue;
        };
        if cells.iter().any(|voltage| *voltage > 0.0) {
            rows.push(row);
            lengths.push(cells.len());
            voltages.extend(cells.iter().map(|voltage| f64::from(*voltage)));
        }
    }
    let Some(cell_num) = lengths.iter().max() else {
        return Ok(());
    };

    let names = (1..=*cell_num).map(|cell| format!("{name} {cell} (V)"));
    // The categorical colors in their order, Rerun's own beyond them
    let colors = palette::SERIES
        .iter()
        .take(*cell_num)
        .map(|rgb| color(*rgb));
    rec.log_static(
        entity,
        &SeriesLines::new().with_names(names).with_colors(colors),
    )?;
    rec.send_columns(
        entity,
        time_columns(frames, &rows),
        Scalars::new(voltages).columns(lengths)?,
    )?;
    Ok(())
}

/// A state: its entity and its value in a frame. Rerun shows the states in the order of their
/// entities: their number sorts them by importance, the flight mode and the automatic actions
/// first
type State = (&'static str, fn(&Frame) -> Option<StateValue>);

const STATES: &[State] = &[
    ("state/01_flight_mode", |f| {
        f.osd.flyc_state.map(flight_mode)
    }),
    ("state/02_flight_action", |f| {
        f.osd.flight_action.and_then(flight_action)
    }),
    ("state/03_return_home", |f| {
        f.osd.go_home_status.map(return_home)
    }),
    ("state/04_flight_status", |f| {
        Some(match f.osd.is_on_ground {
            true => StateValue::new("Ground", "On ground", palette::NEUTRAL),
            false => StateValue::new("Air", "In air", palette::BLUE),
        })
    }),
    ("state/05_motors", |f| {
        Some(match f.osd.is_motor_on {
            true => StateValue::new("On", "On", palette::GOOD),
            false => StateValue::new("Off", "Off", palette::NEUTRAL),
        })
    }),
    ("state/06_rc_mode", |f| f.rc.mode_switch.map(rc_mode)),
    ("state/07_video", |f| {
        f.camera
            .is_video
            .then(|| StateValue::new("Recording", "Recording", palette::CAMERA))
    }),
    ("state/08_gimbal_mode", |f| f.gimbal.mode.map(gimbal_mode)),
    ("state/09_rtk", |f| f.rtk.solution.and_then(rtk_solution)),
    ("state/10_wind", |f| {
        f.osd.wind_direction.map(wind_direction)
    }),
];

/// A value of a state: its raw value, its label and its color
#[derive(PartialEq)]
struct StateValue {
    value: String,
    label: String,
    color: [u8; 3],
}

impl StateValue {
    fn new(value: impl Into<String>, label: impl Into<String>, color: [u8; 3]) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            color,
        }
    }

    /// A value of an enum, labeled with the words of its name
    fn from_enum(value: impl Debug, color: [u8; 3]) -> Self {
        let value = format!("{value:?}");
        let label = words(&value);
        Self::new(value, label, color)
    }
}

/// The flight mode, with the name shown by the DJI apps: the normal flight with GPS in blue, the
/// automatic takeoffs, landings and returns to home in orange, the assisted modes in aqua, and
/// the modes without GPS or with less protection in the warning color
fn flight_mode(mode: FlightMode) -> StateValue {
    use palette::{AQUA, BLUE, ORANGE, WARNING};
    use FlightMode::*;
    let (label, color) = match mode {
        Manual => ("Manual", WARNING),
        Atti | AttiCourseLock | AttiHover | AttiLimited => ("Atti", WARNING),
        GPSSport => ("Sport", WARNING),
        Hover | GPSBlake | GPSAtti => ("P-GPS", BLUE),
        GPSCourseLock => ("Course lock", AQUA),
        GPSHomeLock => ("Home lock", AQUA),
        GPSHotPoint => ("POI", AQUA),
        GPSWaypoint => ("Waypoints", AQUA),
        GPSFollowMe => ("Follow me", AQUA),
        TrackHeadlock => ("QuickShot", AQUA),
        ActiveTrack | TapFly | Draw | TerrainTracking | Tripod | Cinematic | Pano => {
            return StateValue::from_enum(mode, AQUA)
        }
        AssistedTakeoff | AutoTakeoff | EngineStart => ("Takeoff", ORANGE),
        AutoLanding | AttiLanding | ConfirmLanding | NaviAdvLanding => ("Landing", ORANGE),
        GoHome | NaviAdvGoHome => ("Go home", ORANGE),
        _ => return StateValue::from_enum(mode, BLUE),
    };
    StateValue::new(format!("{mode:?}"), label, color)
}

/// The action of the flight controller, `None` without action: the actions forced by a failure
/// or a low battery in the critical color, the others in the orange of the automatic actions
fn flight_action(action: FlightAction) -> Option<StateValue> {
    use FlightAction::*;
    let color = match action {
        None => return Option::None,
        LowVoltageLanding
        | LowVoltageGoHome
        | SeriousLowVoltageLanding
        | OutOfControlGoHome
        | BatteryForceLanding
        | MotorblockLanding
        | FakeBatteryLanding
        | IMUErrorRTH => palette::CRITICAL,
        _ => palette::ORANGE,
    };
    Some(StateValue::from_enum(action, color))
}

/// The gimbal mode: the usual one in blue, the others in aqua
fn gimbal_mode(mode: GimbalMode) -> StateValue {
    let color = match mode {
        GimbalMode::YawFollow => palette::BLUE,
        GimbalMode::Free | GimbalMode::FPV => palette::AQUA,
        GimbalMode::Unknown(_) => palette::NEUTRAL,
    };
    StateValue::from_enum(mode, color)
}

/// The position of the mode switch, with its letter on the remote controller: the sport mode,
/// faster and with less protection, in the warning color
fn rc_mode(mode: RCModeSwitch) -> StateValue {
    let (label, color) = match mode {
        RCModeSwitch::Sport => ("Sport (S)", palette::WARNING),
        RCModeSwitch::Normal => ("Normal (N)", palette::BLUE),
        RCModeSwitch::Tripod => ("Tripod or Cine (T/C)", palette::AQUA),
        RCModeSwitch::Unknown(_) => return StateValue::from_enum(mode, palette::NEUTRAL),
    };
    StateValue::new(format!("{mode:?}"), label, color)
}

/// The solution of the RTK positioning, `None` without RTK: fixed, precise to a few centimeters,
/// in the good color, float in the warning color, single, without correction, in gray
fn rtk_solution(solution: RtkSolution) -> Option<StateValue> {
    let color = match solution {
        RtkSolution::None => return None,
        RtkSolution::Fixed => palette::GOOD,
        RtkSolution::Float => palette::WARNING,
        RtkSolution::Single | RtkSolution::Unknown(_) => palette::NEUTRAL,
    };
    Some(StateValue::from_enum(solution, color))
}

/// The direction the wind comes from
fn wind_direction(direction: WindDirection) -> StateValue {
    use WindDirection::*;
    let label = match direction {
        North => "From N",
        NorthEast => "From NE",
        East => "From E",
        SouthEast => "From SE",
        South => "From S",
        SouthWest => "From SW",
        West => "From W",
        NorthWest => "From NW",
        Unknown(_) => return StateValue::from_enum(direction, palette::NEUTRAL),
    };
    StateValue::new(format!("{direction:?}"), label, palette::NEUTRAL)
}

/// The phase of the return to home, in the orange of the automatic actions
fn return_home(status: GoHomeStatus) -> StateValue {
    let color = match status {
        GoHomeStatus::Standby => palette::NEUTRAL,
        _ => palette::ORANGE,
    };
    StateValue::from_enum(status, color)
}

/// The words of a name in camel case, keeping its acronyms: `IMUErrorRTH` is `IMU error RTH`
fn words(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        let previous = i.checked_sub(1).map(|i| chars[i]);
        let next = chars.get(i + 1);
        let starts_word = c.is_uppercase()
            && previous.is_some_and(|previous| {
                previous.is_lowercase()
                    || (previous.is_uppercase() && next.is_some_and(|next| next.is_lowercase()))
            });
        match words.last_mut() {
            Some(word) if !starts_word => word.push(*c),
            _ => words.push(c.to_string()),
        }
    }
    words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let is_acronym = word.len() > 1 && word.chars().all(|c| !c.is_lowercase());
            if i == 0 || is_acronym {
                word.clone()
            } else {
                word.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// States of the aircraft, logged when they change, with the labels and colors of their values.
/// A state that never changes isn't shown.
fn log_states(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    for (entity, state) in STATES {
        let (rows, states) = changes(frames, state);
        let (rows, mut states) = merge_same_labels(rows, states);
        let rows = match *entity == "state/10_wind" {
            true => {
                let (rows, held_states) = steady_wind(frames, rows, states);
                states = held_states;
                rows
            }
            false => rows,
        };
        if states.len() <= 1 {
            continue;
        }
        send_states(rec, frames, entity, &rows, states)?;
    }
    Ok(())
}

/// The changes of a state without those to a value of the same label: the flight modes EngineStart
/// then AutoTakeoff are both a takeoff. The state keeps the value of its first change.
fn merge_same_labels(
    rows: Vec<usize>,
    states: Vec<Option<StateValue>>,
) -> (Vec<usize>, Vec<Option<StateValue>>) {
    let mut merged: Vec<(usize, Option<StateValue>)> = Vec::new();
    for (row, state) in rows.into_iter().zip(states) {
        let label = |state: &Option<StateValue>| state.as_ref().map(|state| state.label.clone());
        if merged
            .last()
            .is_none_or(|(_, last)| label(last) != label(&state))
        {
            merged.push((row, state));
        }
    }
    merged.into_iter().unzip()
}

/// Shortest duration of a wind direction, in seconds: the estimate swings between two neighbor
/// directions
const WIND_STEADY_DURATION: f64 = 5.0;

/// The changes of the wind direction, steady: the wind is estimated from time to time, so its last
/// direction holds until the next one, and a direction lasting less than a few seconds is dropped
fn steady_wind(
    frames: &[Frame],
    rows: Vec<usize>,
    states: Vec<Option<StateValue>>,
) -> (Vec<usize>, Vec<Option<StateValue>>) {
    let has_flight_time = frames.iter().any(|frame| frame.osd.fly_time > 0.0);
    let time = |row: usize| flight_time(frames, row, has_flight_time);
    let estimates: Vec<(usize, StateValue)> = rows
        .into_iter()
        .zip(states)
        .filter_map(|(row, state)| Some((row, state?)))
        .collect();
    let mut steady: Vec<(usize, Option<StateValue>)> = Vec::new();
    for (index, (row, state)) in estimates.iter().enumerate() {
        let end = estimates
            .get(index + 1)
            .map_or(time(frames.len() - 1), |(next, _)| time(*next));
        let is_steady = end - time(*row) >= WIND_STEADY_DURATION;
        let is_new = steady
            .last()
            .is_none_or(|(_, last)| last.as_ref() != Some(state));
        if is_steady && is_new {
            steady.push((
                *row,
                Some(StateValue::new(
                    state.value.clone(),
                    state.label.clone(),
                    state.color,
                )),
            ));
        }
    }
    steady.into_iter().unzip()
}

/// Logs the changes of a state, with the labels and colors of its values
fn send_states(
    rec: &RecordingStream,
    frames: &[Frame],
    entity: &str,
    rows: &[usize],
    states: Vec<Option<StateValue>>,
) -> ExportResult {
    let mut config: Vec<&StateValue> = Vec::new();
    for value in states.iter().flatten() {
        if !config.iter().any(|known| known.value == value.value) {
            config.push(value);
        }
    }
    rec.log_static(
        entity,
        &StateConfiguration::new()
            .with_values(config.iter().map(|value| value.value.clone()))
            .with_labels(config.iter().map(|value| value.label.clone()))
            .with_colors(config.iter().map(
                |StateValue {
                     color: [r, g, b], ..
                 }| Color::from_rgb(*r, *g, *b),
            )),
    )?;

    // An empty state ends the previous one: null states aren't valid in a recording
    let states = states.into_iter().map(|state| match state {
        Some(state) => state.value,
        None => String::new(),
    });
    rec.send_columns(
        entity,
        time_columns(frames, rows),
        StateChange::new()
            .with_state(states)
            .columns_of_unit_batches()?,
    )?;
    Ok(())
}

/// Events of the flight, each kind in its own entity to filter them in the views
type Event = (&'static str, &'static str, fn(&Frame) -> Option<String>);

const EVENTS: &[Event] = &[
    ("events/warnings", TextLogLevel::WARN, |f| {
        (!f.app.warn.is_empty()).then(|| f.app.warn.clone())
    }),
    ("events/tips", TextLogLevel::INFO, |f| {
        (!f.app.tip.is_empty()).then(|| f.app.tip.clone())
    }),
    ("events/photos", TextLogLevel::INFO, |f| {
        f.camera.is_photo.then(|| "Photo".to_string())
    }),
];

/// Tips and warnings of the app, and photos
fn log_events(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    for (entity, level, event) in EVENTS {
        let (rows, texts): (Vec<_>, Vec<_>) = frames
            .iter()
            .enumerate()
            .filter_map(|(row, frame)| Some((row, event(frame)?)))
            .unzip();
        if rows.is_empty() {
            continue;
        }
        rec.log_static(*entity, &TextLog::update_fields().with_level(*level))?;
        rec.send_columns(
            *entity,
            time_columns(frames, &rows),
            TextLog::update_fields()
                .with_many_text(texts)
                .columns_of_unit_batches()?,
        )?;
    }
    Ok(())
}

/// An axis of a stick: its name, its color, the entity of its plot, and its position from -1 to 1
/// on the remote controller and on the screen of the app
type Axis = (
    &'static str,
    [u8; 3],
    &'static str,
    fn(&Frame) -> f32,
    fn(&Frame) -> Option<f32>,
);

/// A stick in mode 2: its entity, the center of its square in the 2D view, the side of its square
/// where its vertical value is written, and its horizontal and vertical axes
type Stick = (&'static str, f32, f32, Axis, Axis);

const STICKS: &[Stick] = &[
    (
        "sticks/2d/left",
        -1.4,
        -1.0,
        (
            "Rudder",
            HORIZONTAL_AXIS_COLOR,
            "sticks/rudder",
            |f| f.rc.rudder_normalized,
            |f| f.app.rudder_normalized,
        ),
        (
            "Throttle",
            VERTICAL_AXIS_COLOR,
            "sticks/throttle",
            |f| f.rc.throttle_normalized,
            |f| f.app.throttle_normalized,
        ),
    ),
    (
        "sticks/2d/right",
        1.4,
        1.0,
        (
            "Aileron",
            HORIZONTAL_AXIS_COLOR,
            "sticks/aileron",
            |f| f.rc.aileron_normalized,
            |f| f.app.aileron_normalized,
        ),
        (
            "Elevator",
            VERTICAL_AXIS_COLOR,
            "sticks/elevator",
            |f| f.rc.elevator_normalized,
            |f| f.app.elevator_normalized,
        ),
    ),
];

/// Whether the sticks of a flight are those of the app: flights without remote controller, flown
/// with the virtual sticks of the screen
fn is_flown_from_app(frames: &[Frame]) -> bool {
    let axes = || STICKS.iter().flat_map(|(_, _, _, x, y)| [x, y]);
    let moves_rc = frames
        .iter()
        .any(|frame| axes().any(|(_, _, _, rc, _)| rc(frame) != 0.0));
    let moves_app = frames
        .iter()
        .any(|frame| axes().any(|(_, _, _, _, app)| app(frame).is_some_and(|v| v != 0.0)));
    !moves_rc && moves_app
}

/// The position of a stick axis in a frame, from -1 to 1
fn axis_position((_, _, _, rc, app): &Axis, frame: &Frame, from_app: bool) -> f32 {
    if from_app {
        app(frame).unwrap_or_default()
    } else {
        rc(frame)
    }
}

/// Colors of the axes in the plots of the sticks: the vertical axis first
const VERTICAL_AXIS_COLOR: [u8; 3] = palette::BLUE;
const HORIZONTAL_AXIS_COLOR: [u8; 3] = palette::ORANGE;

fn color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb(r, g, b)
}

/// Positions of the sticks, of the remote controller or of the app for the flights without remote
/// controller: drawn in the circle of their gate with a trail of their last second, with the
/// values of their axes in percent, and plotted over time
fn log_sticks(rec: &RecordingStream, frames: &[Frame]) -> ExportResult {
    let rows: Vec<usize> = (0..frames.len()).collect();
    let from_app = is_flown_from_app(frames);
    for (entity, center, side, x_axis, y_axis) in STICKS {
        let x = |frame: &Frame| axis_position(x_axis, frame, from_app);
        let y = |frame: &Frame| axis_position(y_axis, frame, from_app);
        let ((x_name, ..), (y_name, ..)) = (x_axis, y_axis);
        let position = |frame: &Frame| {
            let [x, y] = square_to_disk(x(frame), y(frame));
            // The Y axis of the 2D view points down
            (center + x, -y)
        };
        let side_name = if *side < 0.0 { "Left" } else { "Right" };
        let title = match from_app {
            true => format!("{side_name} stick (app)"),
            false => format!("{side_name} stick"),
        };

        // The plots of the axes, over time
        for axis in [x_axis, y_axis] {
            let (name, axis_color, plot, ..) = axis;
            rec.log_static(
                *plot,
                &SeriesLines::new()
                    .with_names([*name])
                    .with_colors([color(*axis_color)]),
            )?;
            let positions = frames
                .iter()
                .map(|frame| f64::from(axis_position(axis, frame, from_app)));
            rec.send_columns(
                *plot,
                time_columns(frames, &rows),
                Scalars::new(positions).columns_of_unit_batches()?,
            )?;
        }

        // The gate of the stick: a dashed circle, its crosshair and its center
        rec.log_static(
            format!("{entity}/gate"),
            &LineStrips2D::new(dashed_circle(*center))
                .with_radii([Radius::new_scene_units(0.014)])
                .with_colors([Color::from_unmultiplied_rgba(255, 255, 255, 70)])
                .with_draw_order(1.0),
        )?;
        rec.log_static(
            format!("{entity}/crosshair"),
            &LineStrips2D::new([
                [(center - 1.08, 0.0), (center + 1.08, 0.0)],
                [(*center, -1.08), (*center, 1.08)],
            ])
            .with_radii([Radius::new_scene_units(0.014)])
            .with_colors([Color::from_unmultiplied_rgba(255, 255, 255, 90)])
            .with_draw_order(2.0),
        )?;
        rec.log_static(
            format!("{entity}/center"),
            &Points2D::new([(*center, 0.0)])
                .with_radii([Radius::new_scene_units(0.035)])
                .with_colors([Color::from_unmultiplied_rgba(255, 255, 255, 140)])
                .with_draw_order(3.0),
        )?;
        // Above the circle, it also keeps the sticks pushed up inside the view, which fits its
        // content
        rec.log_static(
            format!("{entity}/title"),
            &Points2D::new([(*center, -1.55)])
                .with_radii([Radius::new_ui_points(0.0)])
                .with_labels([title])
                .with_colors([color(LABEL_COLOR)])
                .with_show_labels(true),
        )?;

        // The trail of the stick over its last second, fading out: a segment per pair of
        // positions, brighter for the most recent ones
        rec.log_static(
            format!("{entity}/trail"),
            &LineStrips2D::update_fields()
                .with_radii([Radius::new_scene_units(0.025)])
                .with_colors(trail_colors())
                .with_draw_order(3.5),
        )?;
        rec.send_columns(
            format!("{entity}/trail"),
            time_columns(frames, &rows),
            LineStrips2D::update_fields()
                .with_strips((0..frames.len()).flat_map(|row| {
                    // The oldest segments first, missing at the start of the flight
                    (1..TRAIL_LENGTH).map(move |age| {
                        let to = row.saturating_sub(TRAIL_LENGTH - 1 - age);
                        let from = row.saturating_sub(TRAIL_LENGTH - age);
                        [position(&frames[from]), position(&frames[to])]
                    })
                }))
                .columns(vec![TRAIL_LENGTH - 1; frames.len()])?,
        )?;

        // The stick: a blue dot in a white ring, at the scale of the view like the gate
        let layers = [
            ("ring", 0.24, Color::from_rgb(255, 255, 255), 4.0),
            ("dot", 0.18, color(palette::BLUE), 5.0),
        ];
        for (layer, radius, layer_color, draw_order) in layers {
            rec.log_static(
                format!("{entity}/stick/{layer}"),
                &Points2D::update_fields()
                    .with_radii([Radius::new_scene_units(radius)])
                    .with_colors([layer_color])
                    .with_draw_order(draw_order),
            )?;
            rec.send_columns(
                format!("{entity}/stick/{layer}"),
                time_columns(frames, &rows),
                Points2D::update_fields()
                    .with_positions(frames.iter().map(position))
                    .columns_of_unit_batches()?,
            )?;
        }

        // The vertical value on the outer side of the circle, the horizontal value below it. The
        // labels are drawn below their points: they are placed a bit higher
        rec.log_static(
            format!("{entity}/values"),
            &Points2D::update_fields()
                .with_radii([Radius::new_ui_points(0.0)])
                .with_colors([color(LABEL_COLOR)])
                .with_show_labels(true),
        )?;
        let (positions, labels): (Vec<_>, Vec<_>) = frames
            .iter()
            .flat_map(|frame| {
                [
                    ((center + side * 1.7, -0.12), percent(y_name, y(frame))),
                    ((*center, 1.2), percent(x_name, x(frame))),
                ]
            })
            .unzip();
        rec.send_columns(
            format!("{entity}/values"),
            time_columns(frames, &rows),
            Points2D::update_fields()
                .with_positions(positions)
                .with_labels(labels)
                .columns(vec![2; frames.len()])?,
        )?;
    }
    Ok(())
}

/// Number of positions of the trail of a stick: one second of frames
const TRAIL_LENGTH: usize = 10;

/// Colors of the segments of a trail, from the oldest, close to the background, to the most
/// recent, in the blue of the stick
fn trail_colors() -> Vec<Color> {
    let [from, to] = [[20.0, 25.0, 45.0], palette::BLUE.map(f32::from)];
    (1..TRAIL_LENGTH)
        .map(|age| {
            let fraction = age as f32 / (TRAIL_LENGTH - 1) as f32;
            let channel = |i: usize| (from[i] + (to[i] - from[i]) * fraction).round() as u8;
            Color::from_rgb(channel(0), channel(1), channel(2))
        })
        .collect()
}

/// Color of the texts of the sticks
const LABEL_COLOR: [u8; 3] = palette::TEXT;

/// A dashed circle of radius 1, around a center on the X axis
fn dashed_circle(center: f32) -> Vec<[(f32, f32); 2]> {
    const DASHES: usize = 48;
    (0..DASHES)
        .map(|dash| {
            let point = |step: f32| {
                let angle = step / DASHES as f32 * std::f32::consts::TAU;
                (center + angle.cos(), angle.sin())
            };
            [point(dash as f32), point(dash as f32 + 0.5)]
        })
        .collect()
}

/// A stick position in the square of its axes, from -1 to 1, mapped into the circle of its gate:
/// the positions on the axes are kept, the corners come on the circle
fn square_to_disk(x: f32, y: f32) -> [f32; 2] {
    [
        x * (1.0 - y * y / 2.0).max(0.0).sqrt(),
        y * (1.0 - x * x / 2.0).max(0.0).sqrt(),
    ]
}

/// The name of a stick axis and its position from -1 to 1, in percent
fn percent(name: &str, value: f32) -> String {
    format!("{name} {:.0}", value * 100.0)
}

/// The rows where a value changes, with its new value
fn changes<T: PartialEq>(
    frames: &[Frame],
    value: impl Fn(&Frame) -> Option<T>,
) -> (Vec<usize>, Vec<Option<T>>) {
    let mut rows = Vec::new();
    let mut values: Vec<Option<T>> = Vec::new();
    for (row, frame) in frames.iter().enumerate() {
        let value = value(frame);
        let is_new = match values.last() {
            Some(last) => *last != value,
            None => value.is_some(),
        };
        if is_new {
            rows.push(row);
            values.push(value);
        }
    }
    (rows, values)
}

/// The flight time and time of the given frames
fn time_columns(frames: &[Frame], rows: &[usize]) -> [TimeColumn; 2] {
    let has_flight_time = frames.iter().any(|frame| frame.osd.fly_time > 0.0);
    [
        TimeColumn::new_duration_secs(
            FLIGHT_TIME,
            rows.iter()
                .map(|row| flight_time(frames, *row, has_flight_time)),
        ),
        TimeColumn::new_timestamp_nanos_since_epoch(
            TIME,
            rows.iter().map(|row| {
                let date_time = frames[*row].custom.date_time;
                date_time.timestamp_nanos_opt().unwrap_or_default()
            }),
        ),
    ]
}

/// The flight time of a frame in seconds since the first frame, rounded to the millisecond: as a
/// f32, 0.1 s would be 0.100000001 s. The flight time of some enterprise aircraft counts from
/// their start, not from the start of the log. Logs of aircraft without flight time (some
/// aircraft with an A2 flight controller or a Lightbridge 2) use the time of the frames instead.
fn flight_time(frames: &[Frame], row: usize, has_flight_time: bool) -> f64 {
    let Some(first) = frames.first() else {
        return 0.0;
    };
    let seconds = match has_flight_time {
        false => {
            let elapsed = frames[row].custom.date_time - first.custom.date_time;
            elapsed.num_milliseconds() as f64 / 1000.0
        }
        true => f64::from(frames[row].osd.fly_time) - f64::from(first.osd.fly_time),
    };
    (seconds * 1000.0).round() / 1000.0
}

/// A photo of the log: one of the "moments" of the app, up to 4, with the frame where it was
/// taken, found by its position, if any
struct Photo<'a> {
    jpeg: &'a [u8],
    position: Option<[f64; 2]>,
    row: Option<usize>,
}

/// The photos of the log, stored at its end with their thumbnails: the photos are those of the
/// sizes of the details. Each one was taken at the position of a frame, its time.
fn photos<'a>(parser: &DJILog, records: &'a [Record], frames: &[Frame]) -> Vec<Photo<'a>> {
    let details = &parser.details;
    let mut photos = Vec::new();
    for record in records {
        let Record::JPEG(jpeg) = record else {
            continue;
        };
        let index = photos.len();
        if index >= 4 || details.moment_pic_image_buffer_len[index] != jpeg.len() as i32 {
            continue;
        }
        let position = position(
            details.moment_pic_latitude[index],
            details.moment_pic_longitude[index],
        );
        let row = position.and_then(|position| nearest_frame(frames, position));
        photos.push(Photo {
            jpeg,
            position,
            row,
        });
    }
    photos
}

/// The first frame at a position, within a few meters
fn nearest_frame(frames: &[Frame], [latitude, longitude]: [f64; 2]) -> Option<usize> {
    const MAX_DISTANCE: f64 = 5.0;
    frames
        .iter()
        .enumerate()
        .filter_map(|(row, frame)| {
            let aircraft = position(frame.osd.latitude, frame.osd.longitude)?;
            let [east, north] = local([latitude, longitude], aircraft);
            Some((row, f64::from(east.hypot(north))))
        })
        .filter(|(_, distance)| *distance <= MAX_DISTANCE)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(row, _)| row)
}

/// Horizontal field of view of the camera, in degrees: the logs don't have it, typical of the
/// cameras of DJI drones
const CAMERA_FIELD_OF_VIEW: f32 = 70.0;

/// The width and height of a JPEG image, read in its frame header
fn jpeg_size(jpeg: &[u8]) -> Option<[f32; 2]> {
    let mut index = 2;
    while index + 9 < jpeg.len() {
        if jpeg[index] != 0xFF {
            return None;
        }
        let marker = jpeg[index + 1];
        let length = usize::from(u16::from_be_bytes([jpeg[index + 2], jpeg[index + 3]]));
        // The start of frame markers, not the Huffman, arithmetic coding and JPEG extension ones
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let height = u16::from_be_bytes([jpeg[index + 5], jpeg[index + 6]]);
            let width = u16::from_be_bytes([jpeg[index + 7], jpeg[index + 8]]);
            return Some([f32::from(width), f32::from(height)]);
        }
        index += 2 + length;
    }
    None
}

/// The photos at the time they were taken, else at the start of the flight, where they were
/// taken on the map, and in the 3D view in the camera that took them, at the position of the
/// aircraft and in the direction of the gimbal
fn log_photos(rec: &RecordingStream, frames: &[Frame], photos: &[Photo]) -> ExportResult {
    if photos.is_empty() || frames.is_empty() {
        return Ok(());
    }
    let origin = world_origin(frames);
    let track: Vec<[f64; 2]> = frames
        .iter()
        .filter_map(|frame| position(frame.osd.latitude, frame.osd.longitude))
        .collect();
    let size = arrow_size(&track);
    for (index, photo) in photos.iter().enumerate() {
        // The same entity in all the logs, for a view whatever the recording
        rec.send_columns(
            "photos/photo",
            time_columns(frames, &[photo.row.unwrap_or_default()]),
            EncodedImage::from_file_contents(photo.jpeg.to_vec()).columns_of_unit_batches()?,
        )?;

        let (Some(origin), Some(size), Some(position), Some(row)) =
            (origin, size, photo.position, photo.row)
        else {
            continue;
        };
        let camera = format!("world/photos/{}/camera", index + 1);

        let rotation = camera_rotation(&frames[row]);
        let [east, north] = local(origin, position);
        rec.log_static(
            format!("world/photos/{}", index + 1),
            &Transform3D::default()
                .with_translation([east, north, frames[row].osd.height])
                .with_quaternion(RotationQuat(Quaternion::from_xyzw(rotation))),
        )?;
        for entity in [format!("world/photos/{}", index + 1), camera.clone()] {
            rec.log_static(entity, &TransformAxes3D::new(0.0))?;
        }

        let [width, height] = jpeg_size(photo.jpeg).unwrap_or([4.0, 3.0]);
        let focal = width / 2.0 / (CAMERA_FIELD_OF_VIEW / 2.0).to_radians().tan();
        rec.log_static(
            camera.as_str(),
            &Pinhole::from_focal_length_and_resolution([focal, focal], [width, height])
                .with_image_plane_distance(size as f32)
                .with_color(color(palette::CAMERA)),
        )?;
        rec.log_static(
            camera.as_str(),
            &EncodedImage::from_file_contents(photo.jpeg.to_vec()),
        )?;
    }

    let positions: Vec<[f64; 2]> = photos.iter().filter_map(|photo| photo.position).collect();
    if !positions.is_empty() {
        rec.log_static(
            "map/photos",
            &GeoPoints::from_lat_lon(positions)
                .with_radii([Radius::new_ui_points(5.0)])
                .with_colors([color(palette::MAP_CAMERA)]),
        )?;
    }

    let Some(origin) = world_origin(frames) else {
        return Ok(());
    };
    let (points, labels): (Vec<_>, Vec<_>) = photos
        .iter()
        .enumerate()
        .filter_map(|(index, photo)| {
            let (position, row) = (photo.position?, photo.row?);
            let [east, north] = local(origin, position);
            Some((
                [east, north, frames[row].osd.height],
                format!("Photo {}", index + 1),
            ))
        })
        .unzip();
    if !points.is_empty() {
        rec.log_static(
            "world/photos",
            &Points3D::new(points)
                .with_radii([Radius::new_ui_points(5.0)])
                .with_colors([color(palette::CAMERA)])
                .with_labels(labels)
                .with_show_labels(true),
        )?;
    }
    Ok(())
}

/// Layout of the views, in a tab per topic: the flight (3D, sticks, map, states and plots), the
/// battery, and each battery of the aircraft with two batteries, the photos of the logs with
/// photos, the controls, the navigation and the details of the log
fn blueprint(has_two_batteries: bool, has_photos: bool, has_rtk: bool) -> Blueprint {
    let plot = |name: &str, origin: &str| TimeSeriesView::new(name).with_origin(origin);

    let flight = Horizontal::new([
        Vertical::new([
            Spatial3DView::new("3D").with_origin("world").into(),
            Horizontal::new([
                Spatial2DView::new("Sticks").with_origin("sticks/2d").into(),
                MapView::new("Map").with_origin("map").into(),
            ])
            .into(),
        ])
        .with_row_shares([2.0, 1.0])
        .into(),
        // The events are in the details tab: the changes of flight mode would repeat the states
        Vertical::new([
            StateTimelineView::new("States").with_origin("state").into(),
            Grid::new([
                plot("Height", "height").into(),
                plot("Speed", "speed").into(),
                plot("Attitude", "attitude").into(),
                plot("Distance", "distance").into(),
            ])
            .with_grid_columns(2)
            .into(),
        ])
        .with_row_shares([1.0, 2.0])
        .into(),
    ])
    .with_name("Flight")
    .with_column_shares([1.1, 1.0]);

    // With two batteries, the battery tab compares them, and their cells are in their own tabs
    let cells = (!has_two_batteries).then(|| plot("Cells", "battery/cells").into());
    let battery = Grid::new(
        [plot("Charge level", "battery/charge_level").into()]
            .into_iter()
            .chain(cells)
            .chain([
                plot("Voltage", "battery/voltage").into(),
                plot("Current", "battery/current").into(),
                plot("Temperature", "battery/temperature").into(),
                plot("Capacity", "battery/capacity").into(),
                plot("Remaining time", "battery/time").into(),
            ]),
    )
    .with_name("Battery")
    .with_grid_columns(2);

    // The values of a battery alone, beside the battery tab which compares them
    let battery_pack = |battery: u8| {
        let pack_plot = |name: &str, values: &str| {
            TimeSeriesView::new(name)
                .with_origin("battery")
                .with_contents([format!("/battery/{values}/{battery}")])
                .into()
        };
        Grid::new([
            pack_plot("Charge level", "charge_level"),
            pack_plot("Cells", "cells"),
            pack_plot("Voltage", "voltage"),
            pack_plot("Current", "current"),
            pack_plot("Temperature", "temperature"),
            pack_plot("Capacity", "capacity"),
        ])
        .with_name(format!("Battery {battery}"))
        .with_grid_columns(2)
        .into()
    };
    let batteries: Vec<ContainerLike> = match has_two_batteries {
        true => vec![battery_pack(1), battery_pack(2)],
        false => Vec::new(),
    };

    let controls = Grid::new([
        Spatial2DView::new("Sticks").with_origin("sticks/2d").into(),
        plot("Gimbal", "gimbal").into(),
        plot("Left stick", "sticks")
            .with_contents(["/sticks/throttle", "/sticks/rudder"])
            .into(),
        plot("Right stick", "sticks")
            .with_contents(["/sticks/elevator", "/sticks/aileron"])
            .into(),
    ])
    .with_name("Controls")
    .with_grid_columns(2);

    let navigation = [
        plot("GPS", "gps").into(),
        plot("Signal", "signal").into(),
        plot("Altitude", "altitude").into(),
        plot("Height", "height").into(),
        plot("Obstacles", "obstacles").into(),
    ]
    .into_iter()
    .chain(has_rtk.then(|| plot("RTK precision", "rtk").into()));
    let navigation = Grid::new(navigation)
        .with_name("Navigation")
        .with_grid_columns(2);

    let details = Horizontal::new([
        TextDocumentView::new("Details")
            .with_origin("details")
            .into(),
        TextLogView::new("Events").with_origin("events").into(),
    ])
    .with_name("Details");

    // The photo taken last at the time cursor, beside the cameras of the photos in 3D and the
    // places where they were taken
    let photos = has_photos.then(|| {
        Horizontal::new([
            Spatial2DView::new("Photo").with_origin("photos").into(),
            Vertical::new([
                Spatial3DView::new("3D").with_origin("world").into(),
                MapView::new("Map").with_origin("map").into(),
            ])
            .into(),
        ])
        .with_name("Photos")
        .with_column_shares([3.0, 2.0])
        .into()
    });

    let tabs = [flight.into(), battery.into()]
        .into_iter()
        .chain(batteries)
        .chain(photos)
        .chain([controls.into(), navigation.into(), details.into()]);
    Blueprint::new(Tabs::new(tabs))
        .with_blueprint_panel(BlueprintPanel::new().with_state(PanelState::Collapsed))
        .with_selection_panel(SelectionPanel::new().with_state(PanelState::Collapsed))
        .with_time_panel(
            TimePanel::new()
                .with_state(PanelState::Collapsed)
                .with_timeline(FLIGHT_TIME),
        )
}

#[cfg(test)]
mod tests {
    use super::{
        attitude, camera_rotation, height_color, jpeg_size, log_flight, multiply, orientation,
        words, HEIGHT_COLORS,
    };
    use dji_log_parser::frame::records_to_frames;
    use dji_log_parser::frame::Frame;
    use dji_log_parser::DJILog;
    use rerun::log::{Chunk, LogMsg};
    use rerun::Color;
    use rerun::{RecordingStreamBuilder, StoreKind};
    use std::collections::BTreeMap;

    /// A vector of the body axes (x right, y forward, z up) rotated to east, north and up
    fn rotate(xyzw: [f32; 4], [x, y, z]: [f32; 3]) -> [f32; 3] {
        let [qx, qy, qz, qw] = xyzw;
        let rotated = multiply(multiply(xyzw, [x, y, z, 0.0]), [-qx, -qy, -qz, qw]);
        [rotated[0], rotated[1], rotated[2]]
    }

    fn attitude_of(yaw: f32, pitch: f32, roll: f32) -> [f32; 4] {
        let mut frame = Frame::default();
        frame.osd.yaw = yaw;
        frame.osd.pitch = pitch;
        frame.osd.roll = roll;
        attitude(&frame)
    }

    fn assert_near(actual: [f32; 3], expected: [f32; 3]) {
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-3,
                "{actual:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn yaw_turns_the_front_clockwise_from_the_north() {
        assert_near(
            rotate(attitude_of(0.0, 0.0, 0.0), [0.0, 1.0, 0.0]),
            [0.0, 1.0, 0.0],
        );
        assert_near(
            rotate(attitude_of(90.0, 0.0, 0.0), [0.0, 1.0, 0.0]),
            [1.0, 0.0, 0.0],
        );
        assert_near(
            rotate(attitude_of(-90.0, 0.0, 0.0), [0.0, 1.0, 0.0]),
            [-1.0, 0.0, 0.0],
        );
    }

    #[test]
    fn positive_pitch_raises_the_nose() {
        let front = rotate(attitude_of(90.0, 30.0, 0.0), [0.0, 1.0, 0.0]);
        assert_near(front, [0.866, 0.0, 0.5]);
    }

    #[test]
    fn positive_roll_lowers_the_right_side() {
        let right = rotate(attitude_of(0.0, 0.0, 30.0), [1.0, 0.0, 0.0]);
        assert_near(right, [0.866, 0.0, -0.5]);
    }

    #[test]
    fn height_colors_follow_the_stops_of_the_gradient() {
        for (level, [red, green, blue]) in HEIGHT_COLORS {
            assert_eq!(height_color(level), Color::from_rgb(red, green, blue));
        }
        // Out of the range of the heights, the colors of the ends
        assert_eq!(height_color(-1.0), height_color(0.0));
        assert_eq!(height_color(2.0), height_color(1.0));
    }

    #[test]
    fn cameras_look_in_the_direction_of_the_gimbal() {
        // The rotation of the cameras of the photos, for a gimbal to the east and 30° down
        let half_turn = std::f32::consts::FRAC_1_SQRT_2;
        let mut frame = Frame::default();
        frame.gimbal.yaw = 90.0;
        frame.gimbal.pitch = -30.0;
        let camera = camera_rotation(&frame);
        assert_eq!(
            camera,
            multiply(
                orientation(90.0, -30.0, 0.0),
                [-half_turn, 0.0, 0.0, half_turn]
            )
        );
        // The camera looks along its z axis, with its y axis down in the image
        assert_near(rotate(camera, [0.0, 0.0, 1.0]), [0.866, 0.0, -0.5]);
        assert_near(rotate(camera, [1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]);
        assert_near(rotate(camera, [0.0, 1.0, 0.0]), [-0.5, 0.0, -0.866]);
    }

    #[test]
    fn size_of_jpeg_images() {
        // A start of image, an application segment, then a baseline frame of 640 × 480
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01,
            0xE0, 0x02, 0x80, 0x03,
        ];
        assert_eq!(jpeg_size(&jpeg), Some([640.0, 480.0]));
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0x00]), None);
    }

    /// The rows over time of each entity of the recording of a fixture log, static rows apart
    fn recorded_rows(fixture: &str) -> (usize, BTreeMap<String, usize>, BTreeMap<String, usize>) {
        let path = format!("../dji-log-parser/tests/fixtures/{fixture}");
        let log = DJILog::from_bytes(std::fs::read(path).unwrap()).unwrap();
        let records = log.records(None).unwrap();
        let frames = records_to_frames(&records, log.details.clone());
        let (rec, storage) = RecordingStreamBuilder::new("test").memory().unwrap();
        log_flight(&rec, &log, &records, &frames).unwrap();
        rec.flush_blocking().unwrap();

        let (mut rows, mut static_rows) = (BTreeMap::new(), BTreeMap::new());
        for message in storage.take() {
            if let LogMsg::ArrowMsg(store, message) = message {
                if store.kind() == StoreKind::Recording {
                    let chunk = Chunk::from_arrow_msg(&message).unwrap();
                    let rows = match chunk.is_static() {
                        true => &mut static_rows,
                        false => &mut rows,
                    };
                    *rows.entry(chunk.entity_path().to_string()).or_default() += chunk.num_rows();
                }
            }
        }
        (frames.len(), rows, static_rows)
    }

    #[test]
    fn recording_of_a_flight() {
        let (frame_count, rows, static_rows) = recorded_rows("v8_mavicpro_2017.txt");
        let rows_of = |entity: &str| rows.get(entity).copied().unwrap_or_default();
        let has = |entity: &str| rows.contains_key(entity) || static_rows.contains_key(entity);

        // A row per frame for the plots, the sticks and the attitude
        for entity in [
            "/height/height",
            "/speed/horizontal",
            "/attitude/yaw",
            "/sticks/throttle",
            "/sticks/2d/left/stick/dot",
            "/world/aircraft",
            "/world/camera",
            "/world/aircraft/obstacles",
        ] {
            assert_eq!(rows_of(entity), frame_count, "{entity}");
        }
        // The map, the states, the events and the details
        for entity in [
            "/map/flight",
            "/map/flight/aircraft",
            "/map/home",
            "/state/01_flight_mode",
            "/state/03_return_home",
            "/state/07_video",
            "/events/tips",
            "/details",
            "/world/camera/view",
            "/obstacles/front",
        ] {
            assert!(has(entity), "{entity}");
        }
        // The 4 photos of the log, at their time and in their cameras
        assert_eq!(rows_of("/photos/photo"), 4);
        for photo in 1..=4 {
            assert!(has(&format!("/world/photos/{photo}/camera")));
        }
        // A single battery: its cells, without the entities of two batteries
        assert!(rows_of("/battery/cells") > 0);
        assert!(!has("/battery/cells/1"));
        assert!(!has("/battery/charge_level/2"));
    }

    #[test]
    fn words_of_camel_case_names() {
        assert_eq!(words("VertLowLimitLanding"), "Vert low limit landing");
        assert_eq!(words("IMUErrorRTH"), "IMU error RTH");
        assert_eq!(words("RCOnekeyGoHome"), "RC onekey go home");
        assert_eq!(words("WPAutoTakeoff"), "WP auto takeoff");
        assert_eq!(words("YawFollow"), "Yaw follow");
        assert_eq!(words("FPV"), "FPV");
        assert_eq!(words("Unknown(5)"), "Unknown(5)");
    }
}
