use serde::Serialize;
use std::borrow::Borrow;
#[cfg(target_arch = "wasm32")]
use tsify_next::Tsify;

use crate::layout::details::Details;
use crate::record::aircraft_info::{AircraftInfo, AircraftInfoMessage};
use crate::record::flight_controller_common_osd_field::FlightControllerCommonOSDField;
use crate::record::osd::{AppCommand, GroundOrSky, OSD};
use crate::record::smart_battery_group::SmartBatteryGroup;
use crate::record::Record;
use crate::utils::append_message;

mod app;
mod battery;
mod camera;
mod custom;
mod details;
mod firmware;
mod gimbal;
mod home;
mod osd;
mod rc;
mod recover;
mod rtk;
mod serial;
mod time;
mod vision;

pub use app::FrameApp;
use battery::valid_life;
pub use battery::{FrameBattery, FrameBatteryPack};
pub use camera::FrameCamera;
pub use custom::FrameCustom;
pub use details::FrameDetails;
pub use firmware::FrameFirmware;
pub use gimbal::FrameGimbal;
pub use home::FrameHome;
pub use osd::FrameOSD;
pub use rc::FrameRC;
use rc::{normalized_stick, signal_percent};
pub use recover::FrameRecover;
pub use rtk::FrameRTK;
pub use serial::FrameSerial;
use time::FrameTimer;
pub use vision::FrameVision;

/// Represents a normalized frame of data from a DJI log.
///
/// A `Frame` is a standardized representation of log data, normalized across
/// different log versions. It provides a consistent and easy-to-use format
/// for analyzing and processing DJI log information.
///
#[derive(Serialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
pub struct Frame {
    pub custom: FrameCustom,
    pub osd: FrameOSD,
    pub gimbal: FrameGimbal,
    pub camera: FrameCamera,
    pub rc: FrameRC,
    /// Values of all batteries: their total on drones with several batteries
    pub battery: FrameBattery,
    /// First battery of the drones with several batteries
    pub battery1: FrameBatteryPack,
    /// Second battery of the drones with several batteries
    pub battery2: FrameBatteryPack,
    pub home: FrameHome,
    pub recover: FrameRecover,
    pub app: FrameApp,
    pub vision: FrameVision,
    pub rtk: FrameRTK,
    pub serial: FrameSerial,
    pub firmware: FrameFirmware,
}

impl Frame {
    /// Resets event-related values of the `Frame` instance.
    ///
    /// This method resets the state of the camera, application tips, and warnings.
    /// Additionally, if the battery cell voltage is estimated, it resets all cell voltages to zero.
    ///
    fn reset(&mut self) {
        self.camera.is_photo = bool::default();
        self.app.tip = String::default();
        self.app.warn = String::default();

        if self.battery.is_cell_voltage_estimated {
            self.battery.cell_voltages.fill(0.0);
        }
    }

    /// Computes derived values based on the current state of the `Frame` instance.
    ///
    /// This method finalizes the state of the `Frame` by computing any values that are
    /// derived from the current attributes. This is typically called after all primary
    /// attributes have been set or modified.
    ///
    fn finalize(&mut self) {
        self.osd.altitude = self.osd.height + self.home.altitude;

        self.home.distance = if has_position(self.osd.latitude, self.osd.longitude)
            && has_position(self.home.latitude, self.home.longitude)
        {
            distance(
                self.osd.latitude,
                self.osd.longitude,
                self.home.latitude,
                self.home.longitude,
            ) as f32
        } else {
            0.0
        };
        if self.home.distance_max < self.home.distance {
            self.home.distance_max = self.home.distance;
        }

        if self.osd.height_max < self.osd.height {
            self.osd.height_max = self.osd.height;
        }
        if self.osd.x_speed_max < self.osd.x_speed {
            self.osd.x_speed_max = self.osd.x_speed;
        }
        if self.osd.y_speed_max < self.osd.y_speed {
            self.osd.y_speed_max = self.osd.y_speed;
        }
        if self.osd.z_speed_max < self.osd.z_speed {
            self.osd.z_speed_max = self.osd.z_speed;
        }
        if self.osd.h_speed_max < self.osd.h_speed {
            self.osd.h_speed_max = self.osd.h_speed;
        }

        if let Some(first_cell) = self.battery.cell_voltages.first() {
            if *first_cell == 0.0 && self.battery.voltage > 0.0 {
                self.battery.is_cell_voltage_estimated = true;
                self.battery
                    .cell_voltages
                    .fill(self.battery.voltage / self.battery.cell_num as f32)
            }
        }

        if self.battery.temperature > self.battery.max_temperature {
            self.battery.max_temperature = self.battery.temperature
        }

        if self.battery.temperature < self.battery.min_temperature
            || self.battery.min_temperature == f32::default()
        {
            self.battery.min_temperature = self.battery.temperature
        }

        let max_voltage = self
            .battery
            .cell_voltages
            .iter()
            .copied()
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(0.0);

        let min_voltage = self
            .battery
            .cell_voltages
            .iter()
            .copied()
            .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(0.0);

        self.battery.cell_voltage_deviation =
            ((max_voltage - min_voltage) * 1000.0).round() / 1000.0;

        if self.battery.cell_voltage_deviation > self.battery.max_cell_voltage_deviation {
            self.battery.max_cell_voltage_deviation = self.battery.cell_voltage_deviation;
        }
    }
}

/// Converts a vector of `Record` objects into a vector of `Frame` objects.
///
/// This function takes a list of `Record` objects and transforms each one into a
/// corresponding `Frame` object. The transformation process normalizes the data
/// across different log versions, creating a standardized format that's easier
/// to work with.
///
/// # Arguments
/// - `records`: The `Record` objects representing the raw log data, owned or borrowed
///   (e.g. `Vec<Record>` or `&[Record]`), so that records can be kept after conversion.
///
/// # Returns
/// - `Vec<Frame>`: A vector of `Frame` objects representing the normalized log data.
///   Each `Frame` corresponds to one or more `Record` objects, depending on the
///   specific normalization logic.
///
pub fn records_to_frames<I>(records: I, details: Details) -> Vec<Frame>
where
    I: IntoIterator,
    I::Item: Borrow<Record>,
{
    Frames::new(records.into_iter(), details).collect()
}

/// Iterator over the frames built from records, see
/// [`DJILog::frames_iter`](crate::DJILog::frames_iter).
pub struct Frames<I> {
    records: I,
    /// None once the last frame is returned
    builder: Option<FrameBuilder>,
    timer: FrameTimer,
}

impl<I> Frames<I> {
    pub(crate) fn new(records: I, details: Details) -> Self {
        Frames {
            records,
            builder: Some(FrameBuilder::new(&details)),
            timer: FrameTimer::default(),
        }
    }
}

impl<I> Frames<I>
where
    I: Iterator,
    I::Item: Borrow<Record>,
{
    /// Builds the next frame from the records, without its time
    fn build(&mut self) -> Option<Frame> {
        let builder = self.builder.as_mut()?;
        for record in self.records.by_ref() {
            if let Some(frame) = builder.push(record.borrow()) {
                return Some(frame);
            }
        }
        self.builder.take()?.finish()
    }
}

impl<I> Iterator for Frames<I>
where
    I: Iterator,
    I::Item: Borrow<Record>,
{
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        let mut frame = self.build()?;
        self.timer.set_time(&mut frame);
        Some(frame)
    }
}

/// Builds the frames from the records, one record at a time.
struct FrameBuilder {
    frame: Frame,
    frame_index: usize,
    /// On drones with several batteries, the battery of index 0 is the total of all batteries
    has_total_battery: bool,
    /// Whether a battery record with the current in amperes was read: the current of the
    /// SmartBattery records is only used without them
    has_battery_current: bool,
    /// Whether a Custom record marked a photo: the photos come from the Custom records then, the
    /// camera records miss some of them
    has_custom_photo: bool,
    /// Whether a camera record was read: the Custom records give the video recording without them
    has_camera_record: bool,
    /// The camera records keep their photo flag for several records
    is_shooting_photo: bool,
    /// Altitude of the home point from the GNSS, more precise than the one of the home records,
    /// which comes from the barometer
    home_altitude: Option<f32>,
    /// Height of the geoid above the ellipsoid at the home point
    geoid_height: Option<f32>,
    /// Previous OSD record: position, flight time and horizontal speed
    previous_osd: Option<(f64, f64, f32, f32)>,
    /// Flight time of the previous OSD record
    previous_fly_time: Option<f32>,
    /// Distance traveled, in meters
    mileage: f64,
    /// Bearing between the last two different positions
    direction_of_travel: Option<f32>,
    /// Serial numbers of the serial number records
    serials: FrameSerial,
    /// Serial numbers of the details and of the recover records, used for the components without
    /// serial number records
    fallback_serials: FrameSerial,
}

impl FrameBuilder {
    fn new(details: &Details) -> Self {
        FrameBuilder {
            frame: Frame {
                battery: FrameBattery {
                    cell_num: details.product_type.battery_cell_num(),
                    cell_voltages: vec![0.0; details.product_type.battery_cell_num() as usize],
                    is_cell_voltage_estimated: true,
                    ..FrameBattery::default()
                },
                serial: FrameSerial::from_details(details),
                ..Frame::default()
            },
            frame_index: 0,
            has_total_battery: false,
            has_battery_current: false,
            is_shooting_photo: false,
            has_custom_photo: false,
            has_camera_record: false,
            home_altitude: None,
            geoid_height: None,
            previous_osd: None,
            previous_fly_time: None,
            mileage: 0.0,
            direction_of_travel: None,
            serials: FrameSerial::default(),
            fallback_serials: FrameSerial::from_details(details),
        }
    }

    /// Adds a record to the current frame. Returns the previous frame when an OSD record starts a
    /// new one.
    fn push(&mut self, record: &Record) -> Option<Frame> {
        let mut completed = None;
        let frame = &mut self.frame;
        match record {
            Record::OSD(osd) => {
                // An OSD record with the flight time of the previous one, in tenths of a second,
                // updates its frame instead of starting a new one. The Mavic 4 Pro writes an extra
                // record about 25 ms after every other one, some apps write each record twice
                // (Mavic 2 Enterprise in version 8), or write the last one again when the next one
                // is late. Logs without flight time (A2 flight controller) keep all their records.
                let is_same_time =
                    osd.fly_time > 0.0 && self.previous_fly_time == Some(osd.fly_time);
                self.previous_fly_time = Some(osd.fly_time);

                if self.frame_index > 0 && !is_same_time {
                    frame.finalize();
                    completed = Some(frame.clone());
                    frame.reset();
                }

                let (distance, bearing) = travel_from_previous_osd(&mut self.previous_osd, osd);
                self.mileage += distance;
                frame.osd.mileage = self.mileage as f32;
                frame.osd.h_speed = horizontal_speed(osd);
                // The direction of the previous record is kept while the position doesn't change
                if let Some(bearing) = bearing {
                    self.direction_of_travel = Some(bearing as f32);
                }
                frame.osd.direction_of_travel =
                    self.direction_of_travel.filter(|_| frame.osd.h_speed > 0.0);

                // Fill OSD record
                frame.osd.fly_time = osd.fly_time;
                frame.osd.latitude = osd.latitude;
                frame.osd.longitude = osd.longitude;
                frame.osd.height = osd.altitude;
                frame.osd.vps_height = osd.s_wave_height;

                frame.osd.x_speed = osd.speed_x;
                frame.osd.y_speed = osd.speed_y;
                frame.osd.z_speed = osd.speed_z;
                frame.osd.pitch = osd.pitch;
                frame.osd.yaw = osd.yaw;
                frame.osd.roll = osd.roll;

                if frame.osd.flyc_state != Some(osd.flight_mode) {
                    append_message(
                        &mut frame.app.tip,
                        &format!("Flight mode changed to {:?}.", osd.flight_mode),
                    );
                }
                frame.osd.flyc_state = Some(osd.flight_mode);
                if let AppCommand::Unknown(0) = osd.app_command {
                    frame.osd.flyc_command = None;
                } else {
                    frame.osd.flyc_command = Some(osd.app_command);
                }
                frame.osd.flight_action = Some(osd.flight_action);
                frame.osd.gps_num = osd.gps_num;
                frame.osd.gps_level = osd.gps_level;
                frame.osd.is_gps_used = osd.is_gps_valid;
                frame.osd.non_gps_cause = Some(osd.non_gps_cause);
                frame.osd.drone_type = Some(osd.drone_type);
                frame.osd.is_swave_work = osd.is_swave_work;
                frame.osd.wave_error = osd.wave_error;
                frame.osd.go_home_status = Some(osd.go_home_status);
                frame.osd.battery_type = Some(osd.battery_type);
                frame.osd.is_on_ground = osd.ground_or_sky == GroundOrSky::Ground;
                frame.osd.is_motor_on = osd.is_motor_up;
                frame.osd.is_motor_blocked = osd.is_motor_blocked;
                frame.osd.motor_start_failed_cause = Some(osd.motor_start_failed_cause);
                frame.osd.is_imu_preheated = osd.is_imu_preheated;
                frame.osd.imu_init_fail_reason = Some(osd.imu_init_fail_reason);
                frame.osd.is_accelerometer_over_range = osd.is_accelerometer_over_range;
                frame.osd.is_barometer_dead_in_air = osd.is_barometer_dead_in_air;
                frame.osd.is_compass_error = osd.is_compass_error;
                frame.osd.is_go_home_height_modified = osd.is_go_home_height_modified;
                frame.osd.can_ioc_work = osd.can_ioc_work;
                frame.osd.is_not_enough_force = osd.is_not_enough_force;
                frame.osd.is_out_of_limit = osd.is_out_of_limit;
                frame.osd.is_propeller_catapult = osd.is_propeller_catapult;
                frame.osd.is_vibrating = osd.is_vibrating;
                frame.osd.is_vision_used = osd.is_vision_used;
                frame.osd.voltage_warning = osd.voltage_warning;
                frame.osd.wind_speed = osd.wind_speed;
                frame.osd.wind_direction = osd.wind_direction;
                frame.osd.position_source = osd.position_source;
                frame.osd.motor_fail_reason = osd.motor_fail_reason;
                frame.osd.control_device = osd.control_device;
                frame.battery.low_warning = Some(osd.low_warning);
                frame.battery.serious_low_warning = Some(osd.serious_low_warning);
                frame.battery.low_warning_go_home = osd.low_warning_go_home;
                frame.battery.serious_low_warning_landing = osd.serious_low_warning_landing;

                self.frame_index += 1;
            }
            Record::Gimbal(gimbal) => {
                frame.gimbal.mode = Some(gimbal.mode);
                frame.gimbal.pitch = gimbal.pitch;
                frame.gimbal.roll = gimbal.roll;
                frame.gimbal.yaw = gimbal.yaw;
                if !frame.gimbal.is_pitch_at_limit && gimbal.is_pitch_at_limit {
                    append_message(&mut frame.app.tip, "Gimbal pitch axis endpoint reached.")
                }
                frame.gimbal.is_pitch_at_limit = gimbal.is_pitch_at_limit;
                if !frame.gimbal.is_roll_at_limit && gimbal.is_roll_at_limit {
                    append_message(&mut frame.app.tip, "Gimbal roll axis endpoint reached.")
                }
                frame.gimbal.is_roll_at_limit = gimbal.is_roll_at_limit;
                if !frame.gimbal.is_yaw_at_limit && gimbal.is_yaw_at_limit {
                    append_message(&mut frame.app.tip, "Gimbal yaw axis endpoint reached.")
                }
                frame.gimbal.is_yaw_at_limit = gimbal.is_yaw_at_limit;
                frame.gimbal.is_stuck = gimbal.is_stuck;
            }
            Record::Camera(camera) => {
                self.has_camera_record = true;
                if camera.is_shooting_single_photo
                    && !self.is_shooting_photo
                    && !self.has_custom_photo
                {
                    frame.camera.is_photo = true;
                }
                self.is_shooting_photo = camera.is_shooting_single_photo;
                frame.camera.is_video = camera.is_recording;
                frame.camera.sd_card_is_inserted = camera.has_sd_card;
                frame.camera.sd_card_state = Some(camera.sd_card_state);
            }
            Record::RC(rc) => {
                frame
                    .rc
                    .set_sticks(rc.aileron, rc.elevator, rc.throttle, rc.rudder);
                frame.rc.return_button = Some(rc.return_btn);
                frame.rc.shutter_button = Some(rc.shutter_btn_down);
                frame.rc.record_button = Some(rc.record_btn_down);
                frame.rc.playback_button = Some(rc.playback_btn_down);
                frame.rc.c1_button = Some(rc.custom_function_btn1_down);
                frame.rc.c2_button = Some(rc.custom_function_btn2_down);
            }
            Record::RCDisplayField(rc) => {
                frame
                    .rc
                    .set_sticks(rc.aileron, rc.elevator, rc.throttle, rc.rudder);
                frame.rc.mode_switch = Some(rc.mode_switch);
            }
            Record::AppJoystick(joystick) => {
                frame.app.aileron = Some(joystick.aileron);
                frame.app.elevator = Some(joystick.elevator);
                frame.app.throttle = Some(joystick.throttle);
                frame.app.rudder = Some(joystick.rudder);
                frame.app.aileron_normalized = Some(normalized_stick(joystick.aileron));
                frame.app.elevator_normalized = Some(normalized_stick(joystick.elevator));
                frame.app.throttle_normalized = Some(normalized_stick(joystick.throttle));
                frame.app.rudder_normalized = Some(normalized_stick(joystick.rudder));
            }
            Record::CenterBattery(battery) => {
                // Some logs leave it at 0: the SmartBattery records have it
                if battery.relative_capacity > 0 {
                    frame.battery.charge_level = battery.relative_capacity;
                }
                frame.battery.voltage = battery.voltage;
                frame.battery.current = battery.current.abs();
                self.has_battery_current = true;
                frame.battery.current_capacity = battery.current_capacity as u32;
                frame.battery.full_capacity = battery.full_capacity as u32;
                frame.battery.cycle_count = Some(battery.number_of_discharges);
                frame.battery.life = valid_life(battery.life);
                // Not recorded before version 8
                if battery.temperature != 0.0 {
                    frame.battery.temperature = battery.temperature;
                }
                frame.battery.is_cell_voltage_estimated = false;

                let cell_num = frame.battery.cell_voltages.len();
                if cell_num > 0 {
                    frame.battery.cell_voltages[0] = battery.voltage_cell1;
                }
                if cell_num > 1 {
                    frame.battery.cell_voltages[1] = battery.voltage_cell2;
                }
                if cell_num > 2 {
                    frame.battery.cell_voltages[2] = battery.voltage_cell3;
                }
                if cell_num > 3 {
                    frame.battery.cell_voltages[3] = battery.voltage_cell4;
                }
                if cell_num > 4 {
                    frame.battery.cell_voltages[4] = battery.voltage_cell5;
                }
                if cell_num > 5 {
                    frame.battery.cell_voltages[5] = battery.voltage_cell6;
                }
            }
            Record::SmartBattery(battery) => {
                frame.battery.charge_level = battery.percent;
                frame.battery.voltage = battery.voltage;
                frame.battery.useful_time = Some(battery.useful_time);
                frame.battery.go_home_time = Some(battery.go_home_time);
                frame.battery.land_time = Some(battery.land_time);
                frame.battery.go_home_battery = Some(battery.go_home_battery);
                frame.battery.land_battery = Some(battery.land_battery);
                frame.battery.status = Some(battery.status);
                frame.battery.is_low_warning = battery.is_low_warning;
                frame.battery.is_serious_low_warning = battery.is_serious_low_warning;
                frame.battery.is_go_home_battery_reached = battery.is_go_home_battery_reached;
                frame.battery.is_land_battery_reached = battery.is_land_battery_reached;
                frame.battery.go_home_status = Some(battery.go_home_status);
                frame.battery.go_home_countdown =
                    (battery.go_home_countdown > 0).then_some(battery.go_home_countdown);
                // In milliamperes in the logs without other current, written by recent aircraft
                if !self.has_battery_current {
                    frame.battery.current = battery.current / 1000.0;
                }
            }
            Record::FlightControllerCommonOSDField(FlightControllerCommonOSDField::BatteryOsd(
                battery,
            )) => {
                frame.battery.useful_time = Some(battery.useful_time);
                frame.battery.go_home_time = battery.go_home_time;
                frame.battery.land_time = Some(battery.land_time);
                frame.battery.go_home_battery = Some(battery.go_home_battery.into());
                frame.battery.land_battery = Some(battery.land_battery.into());
            }
            Record::SmartBatteryGroup(battery_group) => match battery_group {
                SmartBatteryGroup::SmartBatteryStatic(battery) => {
                    match battery.index {
                        1 => frame.battery1.update_static(battery),
                        2 => frame.battery2.update_static(battery),
                        _ => {}
                    }
                    // The first battery stands for all of them in logs without a total
                    if battery.index == 0 || (battery.index == 1 && !self.has_total_battery) {
                        frame.battery.cycle_count = Some(battery.loop_times);
                        frame.battery.life = valid_life(battery.battery_life);
                    }
                }
                SmartBatteryGroup::SmartBatteryDynamic(battery) => {
                    self.has_total_battery |= battery.index == 0;
                    match battery.index {
                        1 => frame.battery1.update(battery),
                        2 => frame.battery2.update(battery),
                        _ => {}
                    }
                    // The first battery stands for all of them in logs without a total
                    if battery.index == 0 || (battery.index == 1 && !self.has_total_battery) {
                        frame.battery.voltage = battery.current_voltage;
                        frame.battery.current = battery.current_current;
                        self.has_battery_current = true;
                        frame.battery.current_capacity = battery.remained_capacity;
                        frame.battery.full_capacity = battery.full_capacity;
                        frame.battery.charge_level = battery.capacity_percent;
                        frame.battery.temperature = battery.temperature;
                    }
                }
                SmartBatteryGroup::SmartBatterySingleVoltage(battery) => {
                    match battery.index {
                        1 => frame.battery1.cell_voltages = Some(battery.cell_voltages.clone()),
                        2 => frame.battery2.cell_voltages = Some(battery.cell_voltages.clone()),
                        _ => {}
                    }
                    // The cells of the first battery stand for all of them
                    if battery.index <= 1 {
                        let cell_num = frame
                            .battery
                            .cell_voltages
                            .len()
                            .min(battery.cell_count as usize);

                        frame.battery.is_cell_voltage_estimated = false;

                        frame.battery.cell_voltages[..cell_num]
                            .copy_from_slice(&battery.cell_voltages[..cell_num]);
                    }
                }
            },
            Record::VisionGroup(group) => {
                for entry in &group.entries {
                    frame.vision.update(entry);
                }
            }
            Record::OFDM(ofdm) => {
                let signal = Some(signal_percent(ofdm.signal, frame.osd.drone_type));
                if ofdm.is_up {
                    frame.rc.uplink_signal = signal;
                } else {
                    frame.rc.downlink_signal = signal;
                }
            }
            Record::Custom(custom) => {
                frame.custom.date_time = custom.update_timestamp;
                if custom.camera_shoot == 1 && custom.video_shoot == 0 {
                    frame.camera.is_photo = true;
                    self.has_custom_photo = true;
                }
                if !self.has_camera_record && custom.camera_shoot == 0 {
                    match custom.video_shoot {
                        1 => frame.camera.is_video = true,
                        2 => frame.camera.is_video = false,
                        _ => {}
                    }
                }
            }
            Record::Home(home) => {
                // Before the GNSS fix, the position is a sentinel value out of range
                if home.latitude.abs() <= 90.0 && home.longitude.abs() <= 180.0 {
                    frame.home.latitude = home.latitude;
                    frame.home.longitude = home.longitude;
                }
                frame.home.altitude = self.home_altitude.unwrap_or(home.altitude);
                frame.home.height_limit = home.max_allowed_height;
                frame.home.is_home_record = home.is_home_record;
                frame.home.go_home_mode = Some(home.go_home_mode);
                frame.home.is_dynamic_home_point_enabled = home.is_dynamic_home_point_enabled;
                frame.home.is_near_distance_limit = home.is_near_distance_limit;
                frame.home.is_near_height_limit = home.is_near_height_limit;
                frame.home.is_compass_calibrating = home.is_compass_adjust;
                if home.is_compass_adjust {
                    frame.home.compass_calibration_state = Some(home.compass_state);
                }
                frame.home.is_multiple_mode_enabled = home.is_multiple_mode_open;
                frame.home.is_beginner_mode = home.is_beginner_mode;
                frame.home.is_ioc_enabled = home.is_ioc_open;
                if home.is_ioc_open {
                    frame.home.ioc_mode = Some(home.ioc_mode);
                }
                frame.home.go_home_height = home.go_home_height;
                if home.is_ioc_open {
                    frame.home.ioc_course_lock_angle = Some(home.ioc_course_lock_angle);
                }
                frame.home.max_allowed_height = home.max_allowed_height;
                frame.home.current_flight_record_index = home.current_flight_record_index;
                frame.home.aircraft_head_direction = home.aircraft_head_direction;
            }
            Record::Firmware(firmware) => frame.firmware.update(firmware),
            Record::MCParams(params) => {
                frame.rc.fail_safe_action = Some(params.fail_safe_protection)
            }
            Record::AppGPS(gps) => {
                if has_position(gps.latitude, gps.longitude) {
                    frame.app.latitude = Some(gps.latitude);
                    frame.app.longitude = Some(gps.longitude);
                }
            }
            Record::ComponentSerial(component) => {
                self.serials.update(component);
                frame.serial = self.serials.or(&self.fallback_serials);
            }
            Record::AircraftInfo(AircraftInfo {
                message: AircraftInfoMessage::SerialNumbers(serial_numbers),
                ..
            }) => {
                self.serials.update_batteries(&serial_numbers.battery_sns);
                frame.serial = self.serials.or(&self.fallback_serials);
            }
            Record::Recover(recover) => {
                self.fallback_serials.update_from_recover(recover);
                frame.serial = self.serials.or(&self.fallback_serials);

                frame.recover.app_platform = Some(recover.app_platform.clone());
                frame.recover.app_version = recover.app_version.clone();
                frame.recover.aircraft_name = recover.aircraft_name.clone();
                frame.recover.aircraft_sn = recover.aircraft_sn.clone();
                frame.recover.camera_sn = recover.camera_sn.clone();
                frame.recover.rc_sn = recover.rc_sn.clone();
                frame.recover.battery_sn = recover.battery_sn.clone();
            }
            Record::RTKDifference(rtk) => frame.rtk.update(rtk, self.geoid_height),
            Record::GroundStationPushData(data) => {
                // The first altitude of the home point: the next ones vary with the GNSS noise
                if let (None, Some(geoid_height)) = (self.home_altitude, data.geoid_height) {
                    if data.home_ellipsoid_height != 0.0 {
                        let altitude = data.home_ellipsoid_height - geoid_height;
                        self.geoid_height = Some(geoid_height);
                        self.home_altitude = Some(altitude);
                        frame.home.altitude = altitude;
                    }
                }
            }
            Record::GOBusiness(business) => {
                for tip in business.tips.iter().flatten() {
                    append_message(&mut frame.app.tip, tip.text.as_str());
                }
                for warning in business.warnings.iter().flatten() {
                    if warning.level.unwrap_or_default() >= 2 {
                        append_message(&mut frame.app.warn, warning.text.as_str());
                    } else {
                        append_message(&mut frame.app.tip, warning.text.as_str());
                    }
                }
            }
            Record::AppTip(app_tip) => {
                append_message(&mut frame.app.tip, app_tip.message.as_str());
            }
            Record::AppWarn(app_warn) => {
                append_message(&mut frame.app.warn, app_warn.message.as_str());
            }
            Record::AppSeriousWarn(app_serious_warn) => {
                append_message(&mut frame.app.warn, app_serious_warn.message.as_str());
            }
            _ => {}
        }
        completed
    }

    /// Returns the last frame: a frame is only returned when the next OSD record starts a new one.
    fn finish(mut self) -> Option<Frame> {
        (self.frame_index > 0).then(|| {
            self.frame.finalize();
            self.frame
        })
    }
}

/// Horizontal distance in meters since the previous OSD record: between their positions, or
/// from their speeds while a position is missing. Also the bearing between the positions, in
/// degrees, when they differ.
fn travel_from_previous_osd(
    previous_osd: &mut Option<(f64, f64, f32, f32)>,
    osd: &OSD,
) -> (f64, Option<f64>) {
    let speed = horizontal_speed(osd);
    let previous = previous_osd.replace((osd.latitude, osd.longitude, osd.fly_time, speed));
    let Some((latitude, longitude, fly_time, previous_speed)) = previous else {
        return (0.0, None);
    };
    if has_position(latitude, longitude) && has_position(osd.latitude, osd.longitude) {
        let bearing = (latitude != osd.latitude || longitude != osd.longitude)
            .then(|| bearing(latitude, longitude, osd.latitude, osd.longitude));
        (
            distance(latitude, longitude, osd.latitude, osd.longitude),
            bearing,
        )
    } else if osd.fly_time > fly_time {
        let distance = (previous_speed + speed) / 2.0 * (osd.fly_time - fly_time);
        (f64::from(distance), None)
    } else {
        (0.0, None)
    }
}

/// Whether the coordinates are a position: without a position, they are almost 0, not always
/// exactly
fn has_position(latitude: f64, longitude: f64) -> bool {
    (latitude.abs() > 1e-4 || longitude.abs() > 1e-4)
        && latitude.abs() <= 90.0
        && longitude.abs() <= 180.0
}

/// Horizontal speed in meters per second, with a square root rather than `hypot` to get the same
/// result in WebAssembly
fn horizontal_speed(osd: &OSD) -> f32 {
    (osd.speed_x * osd.speed_x + osd.speed_y * osd.speed_y).sqrt()
}

/// Initial bearing from a position to another, in degrees from the north, from 0 to 360
fn bearing(latitude1: f64, longitude1: f64, latitude2: f64, longitude2: f64) -> f64 {
    let (latitude1, latitude2) = (latitude1.to_radians(), latitude2.to_radians());
    let longitude = (longitude2 - longitude1).to_radians();
    let y = longitude.sin() * latitude2.cos();
    let x = latitude1.cos() * latitude2.sin() - latitude1.sin() * latitude2.cos() * longitude.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// Distance in meters between two positions in degrees, on a sphere of the mean radius of the
/// Earth
fn distance(latitude1: f64, longitude1: f64, latitude2: f64, longitude2: f64) -> f64 {
    const EARTH_RADIUS: f64 = 6_371_000.0;
    let (latitude1, latitude2) = (latitude1.to_radians(), latitude2.to_radians());
    let half_latitude = (latitude2 - latitude1) / 2.0;
    let half_longitude = (longitude2 - longitude1).to_radians() / 2.0;
    let a = half_latitude.sin().powi(2)
        + latitude1.cos() * latitude2.cos() * half_longitude.sin().powi(2);
    2.0 * EARTH_RADIUS * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearing_between_two_positions() {
        assert_eq!(bearing(45.0, 6.0, 46.0, 6.0), 0.0);
        assert!((bearing(0.0, 6.0, 0.0, 7.0) - 90.0).abs() < 1e-9);
        assert!((bearing(46.0, 6.0, 45.0, 6.0) - 180.0).abs() < 1e-9);
        assert!((bearing(0.0, 7.0, 0.0, 6.0) - 270.0).abs() < 1e-9);
    }

    #[test]
    fn distance_between_two_positions() {
        // One degree of latitude, then one degree of longitude at the equator
        assert!((distance(45.0, 6.0, 46.0, 6.0) - 111_195.0).abs() < 1.0);
        assert!((distance(0.0, 6.0, 0.0, 7.0) - 111_195.0).abs() < 1.0);
        assert_eq!(distance(45.0, 6.0, 45.0, 6.0), 0.0);
    }
}
