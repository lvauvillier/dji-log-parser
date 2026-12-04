use csv::{ReaderBuilder, WriterBuilder};
use dji_log_parser::frame::Frame;
use dji_log_parser::frame::FrameDetails;
use dji_log_parser::record::Record;
use dji_log_parser::DJILog;
use flight_model::FlightLog;
use serde::Serialize;

use crate::{Cli, ExportResult, Exporter};

#[derive(Serialize)]
struct FrameWithDetails<'a> {
    frame: &'a Frame,
    details: &'a FrameDetails,
}

#[derive(Default)]
pub struct CSVExporter;

impl Exporter for CSVExporter {
    fn export(
        &self,
        parser: &DJILog,
        _records: &[Record],
        frames: &[Frame],
        _flight: &FlightLog,
        args: &Cli,
    ) -> ExportResult {
        if let Some(csv_path) = &args.csv {
            let mut writer = WriterBuilder::new()
                .has_headers(false)
                .from_path(csv_path)
                .map_err(|error| format!("unable to write {csv_path}: {error}"))?;

            let details: FrameDetails = parser.details.clone().into();
            let Some(first_frame) = frames.first() else {
                return Ok(());
            };

            // The columns of the separate batteries, of the RTK, of the sticks and position of the
            // app, of the serial numbers and of the firmware versions only when the log has them
            let has = |found: fn(&Frame) -> bool| frames.iter().any(found);
            let has_app_sticks = has(|frame| frame.app.aileron.is_some());
            let missing_sections: Vec<&str> = [
                ("BATTERY1.", has(|frame| frame.battery1.voltage.is_some())),
                ("BATTERY2.", has(|frame| frame.battery2.voltage.is_some())),
                (
                    "BATTERY1.cellVoltage",
                    has(|frame| frame.battery1.cell_voltages.is_some()),
                ),
                (
                    "BATTERY2.cellVoltage",
                    has(|frame| frame.battery2.cell_voltages.is_some()),
                ),
                ("RTK.", has(|frame| frame.rtk.solution.is_some())),
                // Also the normalized sticks: their names start with the same prefixes
                ("APP.aileron", has_app_sticks),
                ("APP.elevator", has_app_sticks),
                ("APP.throttle", has_app_sticks),
                ("APP.rudder", has_app_sticks),
                ("APP.latitude", has(|frame| frame.app.latitude.is_some())),
                ("APP.longitude", has(|frame| frame.app.latitude.is_some())),
                (
                    "SERIAL.aircraft",
                    has(|frame| frame.serial.aircraft.is_some()),
                ),
                (
                    "SERIAL.remoteController",
                    has(|frame| frame.serial.remote_controller.is_some()),
                ),
                (
                    "SERIAL.battery1",
                    has(|frame| frame.serial.battery1.is_some()),
                ),
                (
                    "SERIAL.battery2",
                    has(|frame| frame.serial.battery2.is_some()),
                ),
                (
                    "SERIAL.camera1",
                    has(|frame| frame.serial.camera1.is_some()),
                ),
                (
                    "SERIAL.camera2",
                    has(|frame| frame.serial.camera2.is_some()),
                ),
                (
                    "SERIAL.gimbal1",
                    has(|frame| frame.serial.gimbal1.is_some()),
                ),
                (
                    "SERIAL.gimbal2",
                    has(|frame| frame.serial.gimbal2.is_some()),
                ),
                ("SERIAL.ssd", has(|frame| frame.serial.ssd.is_some())),
                (
                    "FIRMWARE.aircraft",
                    has(|frame| frame.firmware.aircraft.is_some()),
                ),
                (
                    "FIRMWARE.remoteController",
                    has(|frame| frame.firmware.remote_controller.is_some()),
                ),
                (
                    "FIRMWARE.battery1",
                    has(|frame| frame.firmware.battery1.is_some()),
                ),
                (
                    "FIRMWARE.battery2",
                    has(|frame| frame.firmware.battery2.is_some()),
                ),
                (
                    "FIRMWARE.camera1",
                    has(|frame| frame.firmware.camera1.is_some()),
                ),
                (
                    "FIRMWARE.camera2",
                    has(|frame| frame.firmware.camera2.is_some()),
                ),
                (
                    "FIRMWARE.gimbal1",
                    has(|frame| frame.firmware.gimbal1.is_some()),
                ),
                (
                    "FIRMWARE.gimbal2",
                    has(|frame| frame.firmware.gimbal2.is_some()),
                ),
            ]
            .into_iter()
            .filter_map(|(prefix, found)| (!found).then_some(prefix))
            .collect();

            let headers = get_headers(first_frame);
            let kept: Vec<bool> = headers
                .iter()
                .map(|header| {
                    !missing_sections
                        .iter()
                        .any(|prefix| header.starts_with(prefix))
                })
                .collect();
            let keep = |fields: Vec<String>| -> Vec<String> {
                fields
                    .into_iter()
                    .zip(&kept)
                    .filter_map(|(field, kept)| kept.then_some(field))
                    .collect()
            };

            let battery_cells = BatteryCells::new(&headers, first_frame);
            writer.write_record(keep(headers))?;
            for frame in frames {
                writer.write_record(keep(battery_cells.fields(frame, &details)))?;
            }
            writer.flush()?;
        }
        Ok(())
    }
}

/// The columns of the cell voltages of each battery: their list, of varying length, can't be
/// serialized as CSV columns, so each battery has a column per cell of the aircraft, empty without
/// the cells of the battery
struct BatteryCells {
    /// Number of cells of the aircraft
    cell_num: usize,
    /// Positions of the first cell column of the batteries 1 and 2
    positions: [usize; 2],
}

impl BatteryCells {
    fn new(headers: &[String], frame: &Frame) -> Self {
        let first_cell = |battery: &str| {
            let header = format!("{battery}.cellVoltage1");
            headers
                .iter()
                .position(|name| *name == header)
                .unwrap_or_default()
        };
        Self {
            cell_num: frame.battery.cell_num.into(),
            positions: [first_cell("BATTERY1"), first_cell("BATTERY2")],
        }
    }

    /// The fields of a row, with the cell voltages of each battery in their columns
    fn fields(&self, frame: &Frame, details: &FrameDetails) -> Vec<String> {
        let mut frame = frame.clone();
        let cells = [
            frame.battery1.cell_voltages.take(),
            frame.battery2.cell_voltages.take(),
        ];
        // Without them, the cells of each battery are serialized as a single empty field
        let mut fields = serialize_fields(&FrameWithDetails {
            frame: &frame,
            details,
        });
        for (position, cells) in self.positions.into_iter().zip(cells) {
            let voltages = (0..self.cell_num).map(|cell| {
                cells
                    .as_ref()
                    .and_then(|cells| cells.get(cell))
                    .map(|voltage| format!("{voltage:?}"))
                    .unwrap_or_default()
            });
            fields.splice(position..=position, voltages);
        }
        fields
    }
}

/// Fields of a row, as the CSV writer serializes them.
fn serialize_fields(row: &FrameWithDetails) -> Vec<String> {
    // Writing to memory fails only if the row can't be serialized, which isn't the case of frames
    let mut row_writer = WriterBuilder::new()
        .has_headers(false)
        .from_writer(Vec::new());
    row_writer.serialize(row).unwrap();
    let data = row_writer.into_inner().unwrap();
    ReaderBuilder::new()
        .has_headers(false)
        .from_reader(data.as_slice())
        .records()
        .next()
        .and_then(Result::ok)
        .map(|record| record.iter().map(String::from).collect())
        .unwrap_or_default()
}

fn get_headers(frame: &Frame) -> Vec<String> {
    let mut headers = vec![
        "CUSTOM.dateTime".to_string(),    // Custom date and time of the frame
        "CUSTOM.time".to_string(),        // Time in seconds since the first frame
        "OSD.flyTime".to_string(),        // Flight time in seconds
        "OSD.latitude".to_string(),       // Latitude in degrees
        "OSD.longitude".to_string(),      // Longitude in degrees
        "OSD.height".to_string(),         // Height above ground level in meters
        "OSD.heightMax".to_string(),      // Maximum height reached in meters
        "OSD.vpsHeight".to_string(),      // Visual Positioning System height in meters
        "OSD.altitude".to_string(),       // Altitude above sea level in meters
        "OSD.xSpeed".to_string(),         // Speed along the X-axis in meters per second
        "OSD.xSpeedMax".to_string(), // Maximum speed reached along the X-axis in meters per second
        "OSD.ySpeed".to_string(),    // Speed along the Y-axis in meters per second
        "OSD.ySpeedMax".to_string(), // Maximum speed reached along the Y-axis in meters per second
        "OSD.zSpeed".to_string(),    // Vertical speed in meters per second
        "OSD.zSpeedMax".to_string(), // Maximum vertical speed reached in meters per second
        "OSD.pitch".to_string(),     // Pitch angle in degrees
        "OSD.roll".to_string(),      // Roll angle in degrees
        "OSD.yaw".to_string(),       // Yaw angle in degrees
        "OSD.flycState".to_string(), // Current flight mode
        "OSD.flycCommand".to_string(), // Current app command
        "OSD.flightAction".to_string(), // Current flight action
        "OSD.isGPSUsed".to_string(), // Indicates if GPS is being used
        "OSD.nonGPSCause".to_string(), // Reason for not using GPS
        "OSD.gpsNum".to_string(),    // Number of GPS satellites detected
        "OSD.gpsLevel".to_string(),  // GPS signal level
        "OSD.droneType".to_string(), // Type of drone
        "OSD.isSwaveWork".to_string(), // Indicates if obstacle avoidance is active
        "OSD.waveError".to_string(), // Indicates if there's an error with obstacle avoidance
        "OSD.goHomeStatus".to_string(), // Current status of the return-to-home function
        "OSD.batteryType".to_string(), // Type of battery
        "OSD.isOnGround".to_string(), // Indicates if the drone is on the ground
        "OSD.isMotorOn".to_string(), // Indicates if the motor is running
        "OSD.isMotorBlocked".to_string(), // Indicates if the motor is blocked
        "OSD.motorStartFailedCause".to_string(), // Reason for motor start failure
        "OSD.isImuPreheated".to_string(), // Indicates if the IMU is preheated
        "OSD.imuInitFailReason".to_string(), // Reason for IMU initialization failure
        "OSD.isAccelerometerOverRange".to_string(), // Indicates if the accelerometer is over range
        "OSD.isBarometerDeadInAir".to_string(), // Indicates if the barometer is malfunctioning in air
        "OSD.isCompassError".to_string(),       // Indicates if there's a compass error
        "OSD.isGoHomeHeightModified".to_string(), // Indicates if the return-to-home height has been modified
        "OSD.canIOCWork".to_string(), // Indicates if Intelligent Orientation Control can work
        "OSD.isNotEnoughForce".to_string(), // Indicates if there's not enough force (e.g., low battery)
        "OSD.isOutOfLimit".to_string(),     // Indicates if the drone is out of its flight limit
        "OSD.isPropellerCatapult".to_string(), // Indicates if propeller catapult protection is active
        "OSD.isVibrating".to_string(),         // Indicates if the drone is experiencing vibrations
        "OSD.isVisionUsed".to_string(), // Indicates if vision positioning system is being used
        "OSD.voltageWarning".to_string(), // Battery voltage warning level
        "OSD.windSpeed".to_string(),    // Wind speed estimated by the aircraft, in m/s
        "OSD.windDirection".to_string(), // Direction the wind comes from
        "OSD.positionSource".to_string(), // Source of the position of the aircraft
        "OSD.mileage".to_string(), // Horizontal distance traveled since the start of the log in meters
        "OSD.hSpeed".to_string(),  // Horizontal speed in meters per second
        "OSD.hSpeedMax".to_string(), // Maximum horizontal speed reached in meters per second
        "OSD.directionOfTravel".to_string(), // Direction of the movement in degrees from the north
        "OSD.motorFailReason".to_string(), // Why the motors failed to start or stopped
        "OSD.controlDevice".to_string(), // Device controlling the aircraft
        "GIMBAL.mode".to_string(), // Current gimbal mode
        "GIMBAL.pitch".to_string(), // Gimbal pitch angle in degrees
        "GIMBAL.roll".to_string(), // Gimbal roll angle in degrees
        "GIMBAL.yaw".to_string(),  // Gimbal yaw angle in degrees
        "GIMBAL.isPitchAtLimit".to_string(), // Indicates if gimbal pitch is at its limit
        "GIMBAL.isRollAtLimit".to_string(), // Indicates if gimbal roll is at its limit
        "GIMBAL.isYawAtLimit".to_string(), // Indicates if gimbal yaw is at its limit
        "GIMBAL.isStuck".to_string(), // Indicates if the gimbal is stuck
        "CAMERA.isPhoto".to_string(), // Indicates if the camera is in photo mode
        "CAMERA.isVideo".to_string(), // Indicates if the camera is in video mode
        "CAMERA.sdCardIsInserted".to_string(), // Indicates if an SD card is inserted
        "CAMERA.sdCardState".to_string(), // Current state of the SD card
        "RC.downlinkSignal".to_string(), // Downlink signal strength
        "RC.uplinkSignal".to_string(), // Uplink signal strength
        "RC.aileron".to_string(),  // Right stick horizontal position (aileron)
        "RC.elevator".to_string(), // Right stick vertical position (elevator)
        "RC.throttle".to_string(), // Left stick vertical position (throttle)
        "RC.rudder".to_string(),   // Left stick horizontal position (rudder)
        "RC.modeSwitch".to_string(), // Position of the flight mode switch
        "RC.returnButton".to_string(), // The return to home button is pressed
        "RC.shutterButton".to_string(), // The shutter button is pressed
        "RC.recordButton".to_string(), // The video recording button is pressed
        "RC.playbackButton".to_string(), // The playback button is pressed
        "RC.c1Button".to_string(), // The C1 custom button is pressed
        "RC.c2Button".to_string(), // The C2 custom button is pressed
        "RC.aileronNormalized".to_string(), // Right stick horizontal position, from -1 to 1
        "RC.elevatorNormalized".to_string(), // Right stick vertical position, from -1 to 1
        "RC.throttleNormalized".to_string(), // Left stick vertical position, from -1 to 1
        "RC.rudderNormalized".to_string(), // Left stick horizontal position, from -1 to 1
        "RC.failSafeAction".to_string(), // Action when the signal of the remote controller is lost
        "BATTERY.chargeLevel".to_string(), // Battery charge level in percentage
        "BATTERY.voltage".to_string(), // Battery voltage
        "BATTERY.current".to_string(), // Battery current
        "BATTERY.currentCapacity".to_string(), // Current battery capacity
        "BATTERY.fullCapacity".to_string(), // Full battery capacity
        "BATTERY.cellNum".to_string(), // Number of battery cells
        "BATTERY.isCellVoltageEstimated".to_string(), // Indicates if cell voltage is derived from global voltage
    ];

    // Cell voltages
    for i in 1..=frame.battery.cell_num {
        headers.push(format!("BATTERY.cellVoltage{}", i));
    }

    headers.extend(vec![
        "BATTERY.cellVoltageDeviation".to_string(), // Deviation in cell voltages
        "BATTERY.maxCellVoltageDeviation".to_string(), // Maximum deviation in cell voltages
        "BATTERY.temperature".to_string(),          // Battery temperature
        "BATTERY.minTemperature".to_string(),       // Minimum battery temperature
        "BATTERY.maxTemperature".to_string(),       // Maximum battery temperature
        "BATTERY.usefulTime".to_string(),           // Flight time left, in seconds
        "BATTERY.goHomeTime".to_string(),           // Time needed to return home, in seconds
        "BATTERY.landTime".to_string(),             // Time needed to land, in seconds
        "BATTERY.goHomeBattery".to_string(),        // Battery needed to return home, in percentage
        "BATTERY.landBattery".to_string(),          // Battery needed to land, in percentage
        "BATTERY.lowWarning".to_string(),           // Low battery warning threshold, in percentage
        "BATTERY.seriousLowWarning".to_string(), // Critical battery warning threshold, in percentage
        "BATTERY.status".to_string(),            // Status bits of the battery
        "BATTERY.isLowWarning".to_string(),      // The charge reached the low warning threshold
        "BATTERY.isSeriousLowWarning".to_string(), // The charge reached the critical threshold
        "BATTERY.isGoHomeBatteryReached".to_string(), // The charge reached the battery needed to return home
        "BATTERY.isLandBatteryReached".to_string(), // The charge reached the battery needed to land
        "BATTERY.goHomeStatus".to_string(),         // Return home status of the battery
        "BATTERY.goHomeCountdown".to_string(),      // Countdown before the return home, in seconds
        "BATTERY.lowWarningGoHome".to_string(),     // Returns home at the low battery warning
        "BATTERY.seriousLowWarningLanding".to_string(), // Lands at the critical battery warning
        "BATTERY.cycleCount".to_string(),           // Number of charge cycles of the battery
        "BATTERY.life".to_string(),                 // Remaining life of the battery, in percentage
        "BATTERY1.chargeLevel".to_string(), // Battery 1 charge level in percentage, on drones with several batteries
        "BATTERY1.voltage".to_string(),     // Battery 1 voltage, on drones with several batteries
        "BATTERY1.current".to_string(),     // Battery 1 current, on drones with several batteries
        "BATTERY1.currentCapacity".to_string(), // Battery 1 current capacity, on drones with several batteries
        "BATTERY1.fullCapacity".to_string(), // Battery 1 full capacity, on drones with several batteries
        "BATTERY1.temperature".to_string(), // Battery 1 temperature, on drones with several batteries
        "BATTERY1.cycleCount".to_string(), // Battery 1 number of charge cycles, on drones with several batteries
        "BATTERY1.life".to_string(), // Battery 1 remaining life in percentage, on drones with several batteries
        "BATTERY2.chargeLevel".to_string(), // Battery 2 charge level in percentage, on drones with several batteries
        "BATTERY2.voltage".to_string(),     // Battery 2 voltage, on drones with several batteries
        "BATTERY2.current".to_string(),     // Battery 2 current, on drones with several batteries
        "BATTERY2.currentCapacity".to_string(), // Battery 2 current capacity, on drones with several batteries
        "BATTERY2.fullCapacity".to_string(), // Battery 2 full capacity, on drones with several batteries
        "BATTERY2.temperature".to_string(), // Battery 2 temperature, on drones with several batteries
        "BATTERY2.cycleCount".to_string(), // Battery 2 number of charge cycles, on drones with several batteries
        "BATTERY2.life".to_string(), // Battery 2 remaining life in percentage, on drones with several batteries
        "HOME.latitude".to_string(), // Home point latitude in degrees
        "HOME.longitude".to_string(), // Home point longitude in degrees
        "HOME.altitude".to_string(), // Home point altitude in meters
        "HOME.heightLimit".to_string(), // Max allowed height in meters
        "HOME.isHomeRecord".to_string(), // Indicates if home point is recorded
        "HOME.goHomeMode".to_string(), // Current return-to-home mode
        "HOME.isDynamicHomePointEnabled".to_string(), // Indicates if dynamic home point is enabled
        "HOME.isNearDistanceLimit".to_string(), // Indicates if the drone is near its distance limit
        "HOME.isNearHeightLimit".to_string(), // Indicates if the drone is near its height limit
        "HOME.isCompassCalibrating".to_string(), // Indicates if compass calibration is in progress
        "HOME.compassCalibrationState".to_string(), // Current state of compass calibration
        "HOME.isMultipleModeEnabled".to_string(), // Indicates if multiple flight modes are enabled
        "HOME.isBeginnerMode".to_string(), // Indicates if beginner mode is active
        "HOME.isIOCEnabled".to_string(), // Indicates if Intelligent Orientation Control is enabled
        "HOME.IOCMode".to_string(),  // Current Intelligent Orientation Control mode
        "HOME.goHomeHeight".to_string(), // Return-to-home height in meters
        "HOME.IOCCourseLockAngle".to_string(), // Intelligent Orientation Control course lock angle
        "HOME.maxAllowedHeight".to_string(), // Maximum allowed height for the drone in meters
        "HOME.currentFlightRecordIndex".to_string(), // Index of the current flight record
        "HOME.aircraftHeadDirection".to_string(), // Raw bit of the home record, of unknown meaning
        "HOME.distance".to_string(), // Horizontal distance to the home point in meters
        "HOME.distanceMax".to_string(), // Maximum horizontal distance to the home point in meters
        "RECOVER.appPlatform".to_string(), // The platform of the app used (e.g., iOS, Android)
        "RECOVER.appVersion".to_string(), // Version of the app used
        "RECOVER.aircraftName".to_string(), // Name of the aircraft
        "RECOVER.aircraftSerial".to_string(), // Serial number of the aircraft
        "RECOVER.cameraSerial".to_string(), // Serial number of the camera
        "RECOVER.rcSerial".to_string(), // Serial number of the remote control
        "RECOVER.batterySerial".to_string(), // Serial number of the battery
        "APP.tip".to_string(),       // App tip
        "APP.warn".to_string(),      // App warning
        "APP.aileron".to_string(),   // Right stick horizontal position of the app
        "APP.elevator".to_string(),  // Right stick vertical position of the app
        "APP.throttle".to_string(),  // Left stick vertical position of the app
        "APP.rudder".to_string(),    // Left stick horizontal position of the app
        "APP.aileronNormalized".to_string(), // Right stick horizontal position of the app, from -1 to 1
        "APP.elevatorNormalized".to_string(), // Right stick vertical position of the app, from -1 to 1
        "APP.throttleNormalized".to_string(), // Left stick vertical position of the app, from -1 to 1
        "APP.rudderNormalized".to_string(), // Left stick horizontal position of the app, from -1 to 1
        "APP.latitude".to_string(),         // Latitude of the mobile device in degrees
        "APP.longitude".to_string(),        // Longitude of the mobile device in degrees
        "VISION.isObstacleAvoidanceEnabled".to_string(), // Indicates if obstacle avoidance is enabled
        "VISION.isCollisionAvoidanceEnabled".to_string(), // Indicates if collision avoidance is enabled
        "VISION.isAvoidingObstacleLegacy".to_string(), // Indicates if the aircraft is avoiding an obstacle, on older aircraft
        "VISION.isBraking".to_string(), // Indicates if the aircraft is braking in front of an obstacle
        "VISION.isRthObstacleAvoidanceEnabled".to_string(), // Indicates if obstacle avoidance is enabled during return to home
        "VISION.isLandingConfirmationNeeded".to_string(), // Indicates if the landing must be confirmed by the pilot
        "VISION.isAtDistanceLimit".to_string(), // Indicates if the aircraft is at its distance limit
        "VISION.isAtAirportBoundary".to_string(), // Indicates if the aircraft is at the boundary of an airport zone
        "VISION.isAvoidingObstacle".to_string(), // Indicates if the aircraft is avoiding an obstacle
        "VISION.isNearHorizontalLimit".to_string(), // Indicates if the aircraft is near its horizontal limit
        "VISION.isAvoidingActiveObstacle".to_string(), // Indicates if the aircraft is avoiding an obstacle moving toward it
        "VISION.isAtLowAltitudeLimit".to_string(), // Indicates if the aircraft is at its low altitude limit
        "VISION.isAtAirportAltitudeLimit".to_string(), // Indicates if the aircraft is at the altitude limit of an airport zone
        "VISION.isAscentLimitedByObstacle".to_string(), // Indicates if the ascent is limited by an obstacle
        "VISION.isAtGroundLimit".to_string(), // Indicates if the aircraft is at its limit above the ground
        "VISION.frontDistance".to_string(), // Distance of the closest obstacle in front, in meters
        "VISION.backDistance".to_string(),  // Distance of the closest obstacle behind, in meters
        "VISION.rightDistance".to_string(), // Distance of the closest obstacle on the right, in meters
        "VISION.leftDistance".to_string(), // Distance of the closest obstacle on the left, in meters
        "VISION.topDistance".to_string(),  // Distance of the closest obstacle above, in meters
        "VISION.bottomDistance".to_string(), // Distance of the closest obstacle below, in meters
        "RTK.solution".to_string(),        // Solution of the RTK positioning
        "RTK.stdLatitude".to_string(),     // Standard deviation of the latitude, in meters
        "RTK.stdLongitude".to_string(),    // Standard deviation of the longitude, in meters
        "RTK.stdAltitude".to_string(),     // Standard deviation of the altitude, in meters
        "RTK.satellites".to_string(),      // Number of satellites of the main antenna
        "RTK.altitude".to_string(),        // Altitude above the sea level, when the geoid is known
        "SERIAL.aircraft".to_string(),     // Serial number of the aircraft
        "SERIAL.remoteController".to_string(), // Serial number of the remote controller
        "SERIAL.battery1".to_string(),     // Serial number of the battery
        "SERIAL.battery2".to_string(),     // Serial number of the second battery
        "SERIAL.camera1".to_string(),      // Serial number of the camera
        "SERIAL.camera2".to_string(),      // Serial number of the second camera
        "SERIAL.gimbal1".to_string(),      // Serial number of the gimbal
        "SERIAL.gimbal2".to_string(),      // Serial number of the second gimbal
        "SERIAL.ssd".to_string(),          // Serial number of the SSD
        "FIRMWARE.aircraft".to_string(),   // Firmware version of the flight controller
        "FIRMWARE.remoteController".to_string(), // Firmware version of the remote controller
        "FIRMWARE.battery1".to_string(),   // Firmware version of the battery
        "FIRMWARE.battery2".to_string(),   // Firmware version of the second battery
        "FIRMWARE.camera1".to_string(),    // Firmware version of the camera
        "FIRMWARE.camera2".to_string(),    // Firmware version of the second camera
        "FIRMWARE.gimbal1".to_string(),    // Firmware version of the gimbal
        "FIRMWARE.gimbal2".to_string(),    // Firmware version of the second gimbal
        "DETAILS.totalTime".to_string(),   // Total flight time in seconds
        "DETAILS.totalDistance".to_string(), // Total distance flown in meters
        "DETAILS.maxHeight".to_string(),   // Maximum height reached during the flight in meters
        "DETAILS.maxHorizontalSpeed".to_string(), // Maximum horizontal speed reached during the flight in meters per second
        "DETAILS.maxVerticalSpeed".to_string(), // Maximum vertical speed reached during the flight in meters per second
        "DETAILS.photoNum".to_string(),         // Number of photos taken during the flight
        "DETAILS.videoTime".to_string(),        // Total video recording time in seconds
        "DETAILS.aircraftName".to_string(),     // Name of the aircraft
        "DETAILS.aircraftSerial".to_string(),   // Serial number of the aircraft
        "DETAILS.cameraSerial".to_string(),     // Serial number of the camera
        "DETAILS.rcSerial".to_string(),         // Serial number of the remote control
        "DETAILS.appPlatform".to_string(),      // The platform of the app used (e.g., iOS, Android)
        "DETAILS.appVersion".to_string(),       // Version of the app used
        "DETAILS.startTime".to_string(),        // Start time of the log
        "DETAILS.productType".to_string(),      // Model of the aircraft
    ]);

    // The cell voltages of each battery, after its other values
    for battery in ["BATTERY1", "BATTERY2"] {
        let temperature = format!("{battery}.temperature");
        if let Some(position) = headers.iter().position(|name| *name == temperature) {
            let cells =
                (1..=frame.battery.cell_num).map(|cell| format!("{battery}.cellVoltage{cell}"));
            headers.splice(position + 1..position + 1, cells);
        }
    }

    headers
}

#[cfg(test)]
mod tests {
    use super::{get_headers, BatteryCells};
    use dji_log_parser::frame::{Frame, FrameDetails};
    use dji_log_parser::DJILog;

    /// A frame of a drone with two batteries of 6 cells, with the cells of the first one only
    fn frame() -> Frame {
        let mut frame = Frame::default();
        frame.battery.cell_num = 6;
        frame.battery.cell_voltages = vec![3.8; 6];
        frame.battery1.voltage = Some(22.8);
        frame.battery1.cell_voltages = Some(vec![3.81, 3.82, 3.83, 3.84, 3.85, 4.0]);
        frame.battery2.voltage = Some(22.9);
        frame.home.latitude = 45.5;
        frame
    }

    #[test]
    fn battery_cells_keep_the_fields_in_their_columns() {
        let frame = frame();
        let headers = get_headers(&frame);
        let log = DJILog::from_bytes(
            include_bytes!("../../../../crates/dji-log-parser/tests/fixtures/v8_mavicpro.txt")
                .to_vec(),
        )
        .unwrap();
        let details: FrameDetails = log.details.into();
        let fields = BatteryCells::new(&headers, &frame).fields(&frame, &details);
        assert_eq!(fields.len(), headers.len());

        let field = |header: &str| &fields[headers.iter().position(|name| name == header).unwrap()];
        assert_eq!(field("BATTERY1.cellVoltage1"), "3.81");
        assert_eq!(field("BATTERY1.cellVoltage6"), "4.0");
        assert_eq!(field("BATTERY2.voltage"), "22.9");
        assert_eq!(field("BATTERY2.cellVoltage1"), "");
        assert_eq!(field("HOME.latitude"), "45.5");
    }
}
