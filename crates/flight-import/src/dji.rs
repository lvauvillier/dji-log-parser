//! DJI flight records (`.txt`), read by `dji-log-parser`.
//!
//! The frames of the parser become channels with generic names, in SI units and the model's
//! conventions: vertical speed positive up, yaw in 0–360, missing values as NaN.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use dji_log_parser::frame::Frame;
use dji_log_parser::layout::details::Details;
use dji_log_parser::record::gimbal::GimbalMode;
use dji_log_parser::record::osd::{FlightMode, GoHomeStatus, PositionSource, WindDirection};
use dji_log_parser::record::rc_display_field::RCModeSwitch;
use dji_log_parser::record::rtk_difference::RtkSolution;
use dji_log_parser::DJILog;
use flight_model::{
    Aircraft, Angle, App, Axis, BatteryChannel, BatteryId, BatteryInfo, Channel, Direction, Event,
    EventKind, Flag, FlightData, FlightLog, Link, LogMeta, Reported, RtkChannel, Series, Severity,
    Source, StateCategory, StateValue, States, Stick, Timeline,
};

use crate::{Confidence, ImportContext, ImportError, Importer, Needs};

pub use dji_log_parser::keychain::KeychainsRequest;
pub use dji_log_parser::Error as ParserError;

/// The keychains of an encrypted log, as the DJI API returns them
pub type Keychains = Vec<Vec<dji_log_parser::keychain::KeychainFeaturePoint>>;

/// Size of the prefix of a log, whose byte 10 is its version
const PREFIX_SIZE: usize = 100;
/// The last version known, with some room for the next ones
const MAX_VERSION: u8 = 20;

pub struct DjiImporter;

impl Importer for DjiImporter {
    fn format(&self) -> &'static str {
        "DJI flight record"
    }

    fn sniff(&self, name: &str, head: &[u8]) -> Confidence {
        let version_ok = head.len() >= PREFIX_SIZE && (1..=MAX_VERSION).contains(&head[10]);
        if !version_ok {
            return Confidence::No;
        }
        if name.to_ascii_lowercase().ends_with(".txt") {
            Confidence::Sure
        } else {
            Confidence::Maybe
        }
    }

    fn needs(&self, bytes: &[u8]) -> Result<Needs, ImportError> {
        let log = parse(bytes)?;
        if log.version < 13 {
            return Ok(Needs::Nothing);
        }
        log.keychains_requests()
            .map(Needs::Keychains)
            .map_err(|error| ImportError::Parse(error.to_string()))
    }

    fn import(&self, bytes: &[u8], ctx: &ImportContext) -> Result<FlightLog, ImportError> {
        let log = parse(bytes)?;
        if log.version >= 13 && ctx.keychains.is_none() {
            return Err(ImportError::NeedsKeychains);
        }
        let frames = log
            .frames(ctx.keychains.clone())
            .map_err(|error| ImportError::Parse(error.to_string()))?;
        Ok(flight_log(&log, &frames))
    }
}

fn parse(bytes: &[u8]) -> Result<DJILog, ImportError> {
    DJILog::from_bytes(bytes.to_vec()).map_err(|error| ImportError::Parse(error.to_string()))
}

/// The flight of a parsed log and its frames, for callers that already have them
pub fn flight_log(log: &DJILog, frames: &[Frame]) -> FlightLog {
    FlightLog::new(FlightData {
        meta: meta(log, frames),
        timeline: timeline(frames, &log.details),
        series: series(frames),
        states: states(frames),
        events: events(frames),
    })
}

fn timeline(frames: &[Frame], details: &Details) -> Timeline {
    // The date of the first frame with one, moved back by its time, so that the date never goes
    // back and keeps the period of the frames; without any, the start time of the details
    let start_time = (details.start_time.timestamp() != 0).then_some(details.start_time);
    let start = frames
        .iter()
        .find(|frame| frame.custom.date_time != DateTime::<Utc>::default())
        .map(|frame| {
            frame.custom.date_time
                - TimeDelta::milliseconds((frame.custom.time * 1000.0).round() as i64)
        })
        .or(start_time);
    Timeline::new(
        start,
        frames.iter().map(|frame| frame.custom.time).collect(),
    )
}

/// Before the GNSS fix, the position is 0 or out of range
fn has_position(frame: &Frame) -> bool {
    let (latitude, longitude) = (frame.osd.latitude, frame.osd.longitude);
    // Before a fix, some aircraft write values a hair from 0 (1e-7°), not exactly 0
    let null_island = latitude.abs() < NO_POSITION && longitude.abs() < NO_POSITION;
    !null_island && latitude.abs() <= 90.0 && longitude.abs() <= 180.0
}

/// The home point is known once recorded, at a position out of null island
fn has_home(frame: &Frame) -> bool {
    let (latitude, longitude) = (frame.home.latitude, frame.home.longitude);
    let null_island = latitude.abs() < NO_POSITION && longitude.abs() < NO_POSITION;
    !null_island && latitude.abs() <= 90.0 && longitude.abs() <= 180.0
}

/// Degrees from 0 under which a latitude and longitude both mean no position: about 10 cm
const NO_POSITION: f64 = 1e-6;

/// Battery values are known once a battery record was read: its voltage isn't 0 anymore
fn has_battery(frame: &Frame) -> bool {
    frame.battery.voltage > 0.0
}

fn yaw(degrees: f32) -> f32 {
    degrees.rem_euclid(360.0)
}

fn nan_if(missing: bool, value: f32) -> f32 {
    if missing {
        f32::NAN
    } else {
        value
    }
}

fn opt(value: Option<f32>) -> f32 {
    value.unwrap_or(f32::NAN)
}

fn series(frames: &[Frame]) -> BTreeMap<Channel, Series> {
    let mut map = BTreeMap::new();
    let mut f32s = |channel: Channel, value: &dyn Fn(&Frame) -> f32| {
        let values: Vec<f32> = frames.iter().map(value).collect();
        // A channel the aircraft never sends: all missing, or all zero
        if values.iter().any(|v| !v.is_nan() && *v != 0.0) {
            map.insert(channel, Series::F32(values));
        }
    };

    // Position
    f32s(Channel::HeightAboveTakeoff, &|f| f.osd.height);
    // Before the first Home record, the altitude of the home point isn't known: the frames take
    // the first one
    let first_home_altitude = frames
        .iter()
        .map(|frame| frame.home.altitude)
        .find(|altitude| *altitude != 0.0);
    f32s(Channel::AltitudeMsl, &|f| match first_home_altitude {
        Some(home) if f.home.altitude == 0.0 => f.osd.height + home,
        _ => f.osd.altitude,
    });
    f32s(Channel::VisionHeight, &|f| {
        nan_if(f.osd.vps_height <= 0.0, f.osd.vps_height)
    });

    // Motion: the parser's speeds are north, east, down
    f32s(Channel::Velocity(Axis::North), &|f| f.osd.x_speed);
    f32s(Channel::Velocity(Axis::East), &|f| f.osd.y_speed);
    f32s(Channel::HorizontalSpeed, &|f| f.osd.h_speed);
    f32s(Channel::VerticalSpeed, &|f| -f.osd.z_speed);
    f32s(Channel::DirectionOfTravel, &|f| {
        f.osd.direction_of_travel.map_or(f32::NAN, yaw)
    });

    // Attitude
    f32s(Channel::Attitude(Angle::Pitch), &|f| f.osd.pitch);
    f32s(Channel::Attitude(Angle::Roll), &|f| f.osd.roll);
    f32s(Channel::Attitude(Angle::Yaw), &|f| yaw(f.osd.yaw));
    f32s(Channel::Gimbal(Angle::Pitch), &|f| f.gimbal.pitch);
    f32s(Channel::Gimbal(Angle::Roll), &|f| f.gimbal.roll);
    f32s(Channel::Gimbal(Angle::Yaw), &|f| yaw(f.gimbal.yaw));

    // Home
    f32s(Channel::DistanceToHome, &|f| {
        nan_if(!has_position(f), f.home.distance)
    });
    f32s(Channel::DistanceTraveled, &|f| f.osd.mileage);

    // Battery, whole
    let total = |channel| Channel::Battery(BatteryId::Total, channel);
    let battery = |value: fn(&Frame) -> f32| move |f: &Frame| nan_if(!has_battery(f), value(f));
    f32s(
        total(BatteryChannel::ChargeLevel),
        &battery(|f| f32::from(f.battery.charge_level)),
    );
    f32s(
        total(BatteryChannel::Voltage),
        &battery(|f| f.battery.voltage),
    );
    f32s(
        total(BatteryChannel::Current),
        &battery(|f| f.battery.current),
    );
    f32s(
        total(BatteryChannel::Temperature),
        &battery(|f| f.battery.temperature),
    );
    f32s(
        total(BatteryChannel::RemainingCapacity),
        &battery(|f| f.battery.current_capacity as f32),
    );
    f32s(
        total(BatteryChannel::CellDeviation),
        &battery(|f| {
            nan_if(
                f.battery.is_cell_voltage_estimated,
                f.battery.cell_voltage_deviation,
            )
        }),
    );
    let cells = frames
        .iter()
        .map(|f| f.battery.cell_voltages.len())
        .max()
        .unwrap_or(0);
    for cell in 0..cells {
        f32s(total(BatteryChannel::CellVoltage(cell as u8 + 1)), &|f| {
            // Cells the parser estimates from the total voltage aren't measures: on some
            // aircraft its count of cells is wrong (5.6 V per cell on a Lightbridge 2)
            let voltage = f.battery.cell_voltages.get(cell).copied().unwrap_or(0.0);
            nan_if(
                voltage <= 0.0 || f.battery.is_cell_voltage_estimated,
                voltage,
            )
        });
    }

    // Battery packs, on aircraft with two
    for (pack, get) in [
        (1u8, (|f: &Frame| &f.battery1) as fn(&Frame) -> &_),
        (2u8, |f: &Frame| &f.battery2),
    ] {
        let id = |channel| Channel::Battery(BatteryId::Pack(pack), channel);
        f32s(id(BatteryChannel::ChargeLevel), &|f| {
            get(f).charge_level.map_or(f32::NAN, f32::from)
        });
        f32s(id(BatteryChannel::Voltage), &|f| opt(get(f).voltage));
        f32s(id(BatteryChannel::Current), &|f| opt(get(f).current));
        f32s(
            id(BatteryChannel::Temperature),
            &|f| opt(get(f).temperature),
        );
        let cells = frames
            .iter()
            .filter_map(|f| get(f).cell_voltages.as_ref().map(Vec::len))
            .max()
            .unwrap_or(0);
        for cell in 0..cells {
            f32s(id(BatteryChannel::CellVoltage(cell as u8 + 1)), &|f| {
                let voltage = get(f)
                    .cell_voltages
                    .as_ref()
                    .and_then(|cells| cells.get(cell).copied())
                    .unwrap_or(0.0);
                nan_if(voltage <= 0.0, voltage)
            });
        }
    }

    // Remote
    f32s(Channel::Stick(Stick::Roll), &|f| f.rc.aileron_normalized);
    f32s(Channel::Stick(Stick::Pitch), &|f| f.rc.elevator_normalized);
    f32s(Channel::Stick(Stick::Throttle), &|f| {
        f.rc.throttle_normalized
    });
    f32s(Channel::Stick(Stick::Yaw), &|f| f.rc.rudder_normalized);
    f32s(Channel::Signal(Link::Uplink), &|f| {
        f.rc.uplink_signal.map_or(f32::NAN, f32::from)
    });
    f32s(Channel::Signal(Link::Downlink), &|f| {
        f.rc.downlink_signal.map_or(f32::NAN, f32::from)
    });

    // Navigation
    f32s(Channel::Satellites, &|f| f32::from(f.osd.gps_num));
    f32s(Channel::PositionQuality, &|f| f32::from(f.osd.gps_level));
    f32s(Channel::Rtk(RtkChannel::LatitudeDeviation), &|f| {
        opt(f.rtk.std_latitude)
    });
    f32s(Channel::Rtk(RtkChannel::LongitudeDeviation), &|f| {
        opt(f.rtk.std_longitude)
    });
    f32s(Channel::Rtk(RtkChannel::AltitudeDeviation), &|f| {
        opt(f.rtk.std_altitude)
    });
    f32s(Channel::Rtk(RtkChannel::Satellites), &|f| {
        f.rtk.satellites.map_or(f32::NAN, f32::from)
    });

    // Environment and obstacles
    f32s(Channel::WindSpeed, &|f| opt(f.osd.wind_speed));
    f32s(Channel::Obstacle(Direction::Front), &|f| {
        opt(f.vision.front_distance)
    });
    f32s(Channel::Obstacle(Direction::Back), &|f| {
        opt(f.vision.back_distance)
    });
    f32s(Channel::Obstacle(Direction::Left), &|f| {
        opt(f.vision.left_distance)
    });
    f32s(Channel::Obstacle(Direction::Right), &|f| {
        opt(f.vision.right_distance)
    });
    f32s(Channel::Obstacle(Direction::Up), &|f| {
        opt(f.vision.top_distance)
    });
    f32s(Channel::Obstacle(Direction::Down), &|f| {
        opt(f.vision.bottom_distance)
    });

    // Latitude and longitude need a f64
    if frames.iter().any(has_position) {
        let position = |value: fn(&Frame) -> f64| {
            Series::F64(
                frames
                    .iter()
                    .map(|f| if has_position(f) { value(f) } else { f64::NAN })
                    .collect(),
            )
        };
        map.insert(Channel::Latitude, position(|f| f.osd.latitude));
        map.insert(Channel::Longitude, position(|f| f.osd.longitude));
    }
    if frames.iter().any(has_home) {
        let home = |value: fn(&Frame) -> f64| {
            Series::F64(
                frames
                    .iter()
                    .map(|f| if has_home(f) { value(f) } else { f64::NAN })
                    .collect(),
            )
        };
        map.insert(Channel::HomeLatitude, home(|f| f.home.latitude));
        map.insert(Channel::HomeLongitude, home(|f| f.home.longitude));
    }
    map
}

/// A condition read from a frame
type FrameFlag = fn(&Frame) -> bool;

fn states(frames: &[Frame]) -> BTreeMap<Channel, States> {
    let mut map = BTreeMap::new();
    let mut add = |channel: Channel, value: &dyn Fn(&Frame) -> Option<StateValue>| {
        if frames.iter().all(|f| value(f).is_none()) {
            return;
        }
        let unknown = StateValue::new("Unknown", StateCategory::Other);
        let states =
            States::from_frames(frames.iter().map(|f| value(f).unwrap_or(unknown.clone())));
        map.insert(channel, states);
    };
    let other = |label: &str| StateValue::new(label, StateCategory::Other);

    add(Channel::FlightMode, &|f| f.osd.flyc_state.map(flight_mode));
    add(Channel::GoHomeStatus, &|f| {
        f.osd.go_home_status.map(return_home)
    });
    add(Channel::MotorsOn, &|f| {
        Some(StateValue::bool(f.osd.is_motor_on))
    });
    add(Channel::OnGround, &|f| {
        Some(match f.osd.is_on_ground {
            true => StateValue::new("On ground", StateCategory::On),
            false => StateValue::new("In air", StateCategory::Off),
        })
    });
    add(Channel::GimbalMode, &|f| {
        f.gimbal.mode.map(|mode| match mode {
            GimbalMode::YawFollow => other("Follow"),
            GimbalMode::Free => other("Free"),
            GimbalMode::FPV => other("FPV"),
            GimbalMode::Unknown(code) => unknown(code),
        })
    });
    add(Channel::RemoteModeSwitch, &|f| {
        f.rc.mode_switch.map(|mode| match mode {
            RCModeSwitch::Sport => StateValue::new("Sport (S)", StateCategory::Sport),
            RCModeSwitch::Normal => StateValue::new("Normal (N)", StateCategory::Positioning),
            RCModeSwitch::Tripod => {
                StateValue::new("Tripod or Cine (T/C)", StateCategory::Positioning)
            }
            RCModeSwitch::Unknown(code) => unknown(code),
        })
    });
    add(Channel::PositionSource, &|f| {
        f.osd.position_source.map(|source| match source {
            PositionSource::Vision => other("Vision"),
            PositionSource::Gnss => other("GNSS"),
            PositionSource::RtkFixed => other("RTK fixed"),
            PositionSource::Unknown(code) => unknown(code),
        })
    });
    add(Channel::RtkSolution, &|f| {
        f.rtk.solution.map(|solution| match solution {
            RtkSolution::None => StateValue::new("None", StateCategory::Off),
            RtkSolution::Single => other("Single"),
            RtkSolution::Float => other("Float"),
            RtkSolution::Fixed => other("Fixed"),
            RtkSolution::Unknown(code) => unknown(code),
        })
    });
    add(Channel::WindDirection, &|f| {
        f.osd.wind_direction.map(|direction| {
            use WindDirection::*;
            match direction {
                North => other("From N"),
                NorthEast => other("From NE"),
                East => other("From E"),
                SouthEast => other("From SE"),
                South => other("From S"),
                SouthWest => other("From SW"),
                West => other("From W"),
                NorthWest => other("From NW"),
                Unknown(code) => unknown(code),
            }
        })
    });

    // Flags: only those that were on at least once
    let flags: [(Flag, FrameFlag); 11] = [
        (Flag::CompassError, |f| f.osd.is_compass_error),
        (Flag::Vibrating, |f| f.osd.is_vibrating),
        (Flag::OutOfLimit, |f| f.osd.is_out_of_limit),
        (Flag::MotorBlocked, |f| f.osd.is_motor_blocked),
        (Flag::NotEnoughForce, |f| f.osd.is_not_enough_force),
        (Flag::LowBattery, |f| f.battery.is_low_warning),
        (Flag::CriticalBattery, |f| f.battery.is_serious_low_warning),
        (Flag::AvoidingObstacle, |f| f.vision.is_avoiding_obstacle),
        (Flag::Braking, |f| f.vision.is_braking),
        (Flag::NearDistanceLimit, |f| f.home.is_near_distance_limit),
        (Flag::NearHeightLimit, |f| f.home.is_near_height_limit),
    ];
    for (flag, on) in flags {
        if frames.iter().any(on) {
            add(Channel::Flag(flag), &|f| Some(StateValue::bool(on(f))));
        }
    }
    map
}

/// A value the parser doesn't name, with its code
fn unknown(code: u8) -> StateValue {
    StateValue::new(format!("Unknown ({code})"), StateCategory::Other).with_code(i64::from(code))
}

/// A flight mode, with the name the DJI apps show and its generic category. The modes the apps
/// show under one name are one value: P-GPS covers three of them.
fn flight_mode(mode: FlightMode) -> StateValue {
    use FlightMode::*;
    use StateCategory::{Attitude, Intelligent, Landing, Positioning, ReturnHome, Sport, Takeoff};
    let (label, category) = match mode {
        Manual => ("Manual", StateCategory::Manual),
        Atti | AttiCourseLock | AttiHover | AttiLimited => ("Atti", Attitude),
        Hover | GPSBlake | GPSAtti => ("P-GPS", Positioning),
        GPSSport => ("Sport", Sport),
        Tripod => ("Tripod", Positioning),
        Cinematic => ("Cine", Positioning),
        GPSNovice => ("Beginner", Positioning),
        GPSGentle => ("Gentle", Positioning),
        GPSAttiWristband => ("Wristband", Positioning),
        Joystick => ("Joystick", Positioning),
        FPV => ("FPV", Positioning),
        GPSCourseLock => ("Course lock", Intelligent),
        GPSHomeLock => ("Home lock", Intelligent),
        GPSHotPoint => ("POI", Intelligent),
        GPSWaypoint => ("Waypoints", Intelligent),
        GPSFollowMe => ("Follow me", Intelligent),
        ActiveTrack => ("ActiveTrack", Intelligent),
        TrackHeadlock | QuickShot => ("QuickShot", Intelligent),
        TapFly => ("TapFly", Intelligent),
        Draw => ("Draw", Intelligent),
        Pano => ("Pano", Intelligent),
        TerrainTracking => ("Terrain follow", Intelligent),
        Farming => ("Farming", Intelligent),
        ClickGo => ("Click and go", Intelligent),
        PalmControl => ("Palm control", Intelligent),
        MasterShots => ("MasterShots", Intelligent),
        EngineStart | AssistedTakeoff | AutoTakeoff => ("Takeoff", Takeoff),
        AutoLanding | AttiLanding | ConfirmLanding => ("Landing", Landing),
        GoHome => ("Go home", ReturnHome),
        Unknown(code) => return unknown(code),
    };
    StateValue::new(label, category)
}

/// The step of a return to home; on standby outside of one
fn return_home(status: GoHomeStatus) -> StateValue {
    let label = match status {
        GoHomeStatus::Standby => return StateValue::new("Standby", StateCategory::Off),
        GoHomeStatus::Preascending => "Preascending",
        GoHomeStatus::Align => "Aligning",
        GoHomeStatus::Ascending => "Ascending",
        GoHomeStatus::Cruise => "Cruising",
        GoHomeStatus::Braking => "Braking",
        GoHomeStatus::Bypassing => "Bypassing",
        GoHomeStatus::Unknown(code) => return unknown(code),
    };
    StateValue::new(label, StateCategory::On)
}

fn events(frames: &[Frame]) -> Vec<Event> {
    let mut events = Vec::new();
    let mut push = |t: f64, kind, severity, message: Option<&str>| {
        events.push(Event {
            t,
            kind,
            severity,
            message: message.map(str::to_owned),
        })
    };
    let mut previous: Option<&Frame> = None;
    for frame in frames {
        let t = frame.custom.time;
        let rose = |on: fn(&Frame) -> bool| on(frame) && !previous.is_some_and(on);
        let fell = |on: fn(&Frame) -> bool| !on(frame) && previous.is_some_and(on);

        // The parser resets tips, warnings and the photo flag at each frame
        // The parser joins the messages of a frame with `; `: each is an event
        for tip in messages(&frame.app.tip) {
            push(t, EventKind::Tip, Severity::Info, Some(tip));
        }
        for warning in messages(&frame.app.warn) {
            push(t, EventKind::Warning, Severity::Warning, Some(warning));
        }
        if frame.camera.is_photo {
            push(t, EventKind::Photo, Severity::Info, None);
        }
        if rose(|f| f.camera.is_video) {
            push(t, EventKind::VideoStart, Severity::Info, None);
        }
        if fell(|f| f.camera.is_video) {
            push(t, EventKind::VideoStop, Severity::Info, None);
        }
        if rose(|f| f.battery.is_low_warning) {
            push(t, EventKind::LowBattery, Severity::Caution, None);
        }
        if rose(|f| f.battery.is_serious_low_warning) {
            push(t, EventKind::CriticalBattery, Severity::Critical, None);
        }
        previous = Some(frame);
    }
    events
}

/// The messages the parser joined in one text
fn messages(text: &str) -> impl Iterator<Item = &str> {
    text.split("; ").map(str::trim).filter(|m| !m.is_empty())
}

fn meta(log: &DJILog, frames: &[Frame]) -> LogMeta {
    let details = &log.details;
    let text = |value: &str| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    // The last serial the frames carry, then the one of the details
    let serial = |get: fn(&Frame) -> &Option<String>| {
        frames
            .iter()
            .rev()
            .find_map(|f| get(f).as_deref().and_then(text))
    };
    let last = |get: fn(&Frame) -> Option<u32>| frames.iter().rev().find_map(get);

    let two_packs = frames.iter().any(|f| f.battery2.voltage.is_some());
    let batteries = if two_packs {
        [
            (1u8, (|f: &Frame| &f.battery1) as fn(&Frame) -> &_),
            (2, |f: &Frame| &f.battery2),
        ]
        .into_iter()
        .map(|(pack, get)| BatteryInfo {
            id: BatteryId::Pack(pack),
            serial: if pack == 1 {
                serial(|f| &f.serial.battery1)
            } else {
                serial(|f| &f.serial.battery2)
            },
            cell_count: frames
                .iter()
                .rev()
                .find_map(|f| get(f).cell_voltages.as_ref().map(|c| c.len() as u8)),
            cycle_count: frames
                .iter()
                .rev()
                .find_map(|f| get(f).cycle_count.map(u32::from)),
            full_capacity: frames.iter().rev().find_map(|f| get(f).full_capacity),
        })
        .collect()
    } else {
        vec![BatteryInfo {
            id: BatteryId::Total,
            serial: serial(|f| &f.serial.battery1),
            cell_count: frames
                .iter()
                .rev()
                .map(|f| f.battery.cell_num)
                .find(|n| *n > 0),
            cycle_count: last(|f| f.battery.cycle_count.map(u32::from)),
            full_capacity: last(|f| Some(f.battery.full_capacity).filter(|c| *c > 0)),
        }]
    };

    let location = [
        &details.sub_street,
        &details.street,
        &details.city,
        &details.area,
    ]
    .into_iter()
    .filter_map(|part| text(part))
    .collect::<Vec<_>>()
    .join(", ");
    let positive = |value: f64| (value > 0.0).then_some(value);

    LogMeta {
        source: Source {
            format: DjiImporter.format().to_owned(),
            format_version: Some(log.version.to_string()),
            importer: crate::IMPORTER.to_owned(),
        },
        aircraft: Aircraft {
            name: text(&details.aircraft_name),
            model: Some(format!("{:?}", details.product_type)),
            serial: serial(|f| &f.serial.aircraft).or_else(|| text(&details.aircraft_sn)),
        },
        camera_serial: text(&details.camera_sn),
        remote_serial: serial(|f| &f.serial.remote_controller).or_else(|| text(&details.rc_sn)),
        batteries,
        app: Some(App {
            name: format!("{:?}", details.app_platform),
            version: text(&details.app_version),
        }),
        location: text(&location),
        reported: Some(Reported {
            duration: positive(details.total_time),
            distance: positive(f64::from(details.total_distance)),
            max_height: positive(f64::from(details.max_height)),
            max_horizontal_speed: positive(f64::from(details.max_horizontal_speed)),
            max_vertical_speed: positive(f64::from(details.max_vertical_speed)),
            photos: u32::try_from(details.capture_num).ok(),
            video_time: positive(details.video_time as f64),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_reads_the_version_of_the_prefix() {
        let mut head = vec![0u8; PREFIX_SIZE];
        head[10] = 14;
        assert_eq!(
            DjiImporter.sniff("DJIFlightRecord.txt", &head),
            Confidence::Sure
        );
        assert_eq!(DjiImporter.sniff("flight.bin", &head), Confidence::Maybe);
        head[10] = 0;
        assert_eq!(
            DjiImporter.sniff("DJIFlightRecord.txt", &head),
            Confidence::No
        );
        assert_eq!(DjiImporter.sniff("a.txt", b"short"), Confidence::No);
    }

    fn frame(latitude: f64, longitude: f64, time: f64, date_time: Option<&str>) -> Frame {
        let mut frame = Frame::default();
        frame.osd.latitude = latitude;
        frame.osd.longitude = longitude;
        frame.osd.height = 2.25;
        frame.home.altitude = 150.0;
        frame.osd.altitude = 152.25;
        frame.custom.time = time;
        if let Some(date_time) = date_time {
            frame.custom.date_time = date_time.parse().unwrap();
        }
        frame
    }

    fn date_times(frames: &[Frame], details: &Details) -> Vec<Option<String>> {
        let timeline = timeline(frames, details);
        timeline
            .t
            .iter()
            .map(|t| timeline.date_time(*t).map(|d| d.to_rfc3339()))
            .collect()
    }

    #[test]
    fn frames_have_the_date_of_the_first_frame_moved_by_their_time() {
        let frames = [
            frame(0.0, 0.0, 0.0, None),
            frame(48.8566, 2.3522, 0.1, Some("2024-09-08T12:54:46.150Z")),
            // The date of the records can go back, not the time of the frames
            frame(48.8567, 2.3524, 0.2, Some("2024-09-08T12:54:46.140Z")),
        ];

        let dates = date_times(&frames, &Details::default());

        assert_eq!(
            dates,
            [
                Some("2024-09-08T12:54:46.050+00:00".into()),
                Some("2024-09-08T12:54:46.150+00:00".into()),
                Some("2024-09-08T12:54:46.250+00:00".into()),
            ]
        );
    }

    #[test]
    fn frames_without_date_take_the_start_time() {
        let details = Details {
            start_time: "2024-09-08T12:54:46Z".parse().unwrap(),
            ..Details::default()
        };
        let frames = [frame(48.8566, 2.3522, 1.5, None)];

        assert_eq!(
            date_times(&frames, &details),
            [Some("2024-09-08T12:54:47.500+00:00".into())]
        );
        assert_eq!(date_times(&frames, &Details::default()), [None]);
    }

    #[test]
    fn frames_before_the_home_point_take_its_first_altitude() {
        let mut before_home = frame(48.8566, 2.3522, 0.0, None);
        before_home.home.altitude = 0.0;
        before_home.osd.altitude = before_home.osd.height;
        let frames = [before_home, frame(48.8566, 2.3522, 0.1, None)];

        let channels = series(&frames);

        let altitude = &channels[&Channel::AltitudeMsl];
        assert!(altitude.iter().all(|a| a == 152.25));
        // Without position, the latitude is missing
        let latitude =
            &series(&[frame(0.0, 0.0, 0.0, None), frame(1.0, 2.0, 0.1, None)])[&Channel::Latitude];
        assert!(latitude.get(0).is_nan() && latitude.get(1) == 1.0);
        // Nor with values a hair from 0
        let latitude = &series(&[frame(-1e-7, 1e-8, 0.0, None), frame(1.0, 2.0, 0.1, None)])
            [&Channel::Latitude];
        assert!(latitude.get(0).is_nan());
    }

    #[test]
    fn yaw_is_brought_into_0_360() {
        assert_eq!(yaw(-90.0), 270.0);
        assert_eq!(yaw(535.0), 175.0);
        assert_eq!(yaw(10.0), 10.0);
    }
}
