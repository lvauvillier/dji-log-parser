# Changelog

## [0.8.0] - 2026-12-03

### Changed

- CLI: the KML track leaves out the positions without GNSS fix (0, 0), and the positions before the first Home record take its altitude instead of 0, as the GeoJSON and GPX tracks.
- CLI: the GeoJSON track leaves out the positions without GNSS fix (0, 0), and the positions before the first Home record take its altitude instead of 0. Its properties have `coordTimes`, the date and time of each position, `startTime` in ISO 8601 and `productType` without extra quotes, and no longer the internal values of the details (`isFavorite`, `isNew`, `needsUpload`, `recordLineCount`, `detailInfoChecksum` and the sizes and positions of the moment pictures). Without two positions, the feature has no geometry.
- Records: the flight modes 36 and 37 are `PalmControl` and `QuickShot`, instead of `NaviAdvGoHome` and `NaviAdvLanding`: the logs show them with the tips of the palm control of the Spark and the QuickShots of the Mini 4 Pro.
- Frames: an OSD record with the flight time of the previous one, in tenths of a second, updates its frame instead of starting a new one, so that each frame has its own flight time. The Mavic 4 Pro writes an extra OSD record about 25 ms after every other one, the Mavic 2 Enterprise logs of version 8 write each record twice, and some older logs write the last OSD record again when the next one is late: their frames had repeated flight times. Logs without flight time keep all their records.

### Added

- Frames: `custom.time`, the time of the frame in seconds since the first frame: its `osd.flyTime`, or its date on logs without flight time. It never goes back, and keeps the gaps of the missing records. In the CSV, the `CUSTOM.time` column.
- CLI: the Rerun timeline uses this time.
- Frames: `battery.cycleCount` and `battery.life`, the number of charge cycles and the remaining life of the battery, in percentage, and the same in `battery1` and `battery2` for each battery of the drones with several batteries. They come from the CenterBattery records in older logs and the SmartBatteryStatic records in recent ones. The life is empty when the log doesn't record it (0 on the Phantom 4 Pro, the Mini 4 Pro or the Mini 5 Pro). In the CSV, the `BATTERY.cycleCount` and `BATTERY.life` columns, and those of `BATTERY1` and `BATTERY2`.
- Library: when the DJI API rejects the department of the log, as for logs written by apps built on the DJI Mobile SDK (Litchi, DroneDeploy, Dronelink…), `fetch_keychains` and `fetch_keychains_async` try the departments of the DJI apps, as the CLI did. `keychains_requests` gives the requests tried, and `Error::is_department_rejected` the error of the DJI API. JS: `fetchKeychains` tries them too.
- Records: `SmartBattery.isGoHomeBatteryReached` and `isLandBatteryReached`, bits 2 and 3 of the status: the charge reached `goHomeBattery`, needed to return home, or `landBattery`, needed to land. The documentation of `status` names the other bits. `SmartBattery.safeFlyRadius` and `current`, two values that weren't decoded: the radius in which the aircraft can return home, in meters, on the aircraft up to the Phantom 4 Pro, and the current drawn from the battery, in milliamperes (milliampere-hours per second in the oldest logs).
- Frames: `battery.isLowWarning`, `isSeriousLowWarning`, `isGoHomeBatteryReached` and `isLandBatteryReached`, the bits 0 to 3 of `battery.status`, also in the CSV.
- Records: the flight mode 58, `MasterShots`.
- Frames: `rc.returnButton`, `shutterButton`, `recordButton`, `playbackButton`, `c1Button` and `c2Button`, the buttons of the remote controller, from the RC records (none in most logs of version 14). Also in the CSV.
- CLI: `--gpx <FILE>`, the flight track in GPX 1.1 with the altitude, the date and time and the speed over the ground (in the Garmin `TrackPointExtension`) of each point, for the photo geotagging, mapping and video overlay tools. The points without GNSS position are left out, and those before the first Home record take its altitude.

### Fixed

- Frames: `camera.isPhoto` and `camera.isVideo` were always false in the logs without camera records (version 6 and older, some of version 10), and `camera.isPhoto` missed photos in the others. They now come from the photo and video flags of the Custom records too: the number of photos matches the details in the logs of the corpus, but for the bursts and intervals. The flags are `Custom.cameraShoot` and `videoShoot` in the records.
- Frames: `battery.current` was 0 in the logs without other battery records than SmartBattery, as most logs of the Mavic 2 and Mavic Air: it now comes from the SmartBattery records.
- Frames: the charge level alternated with 0 in the logs whose CenterBattery records leave it empty.
- Library: logs of version 11 and older that end before their details, usually because the app stopped while it was recording, failed with "detail offset … is beyond end of file". Their records are now read up to the end of the file, and their details come from their first Recover record (aircraft, serial numbers, app), without the address, the totals and the start time. `DJILog.isTruncated` (`isTruncated` in JavaScript) tells these logs, and the CLI warns about them.

## [0.7.0] - 2026-11-29

This release adds a [Rerun](https://rerun.io) export to the CLI, to explore a flight in 3D, on a map and in plots: try the [demos](https://github.com/lvauvillier/dji-log-toolkit#try-it-in-your-browser) in your browser. A [step-by-step guide](https://github.com/lvauvillier/dji-log-toolkit/blob/master/docs/getting-started.md) goes from the log on the phone to the flight in the viewer.

### Changed

- The repository is renamed `dji-log-toolkit`: it holds the library, the CLI and the JS bindings, whose names don't change.
- CLI: without `--output`, the JSON is written to stdout only when no other export is given (or with `--raw`): `dji-log --csv frames.csv log.txt` no longer floods the terminal with the JSON.
- The READMEs are split per project: the library, the CLI and the JS package each have their own, and the crates.io page of `dji-log-parser` shows the one of the library.

### Added

- Frames: `battery1.cellVoltages` and `battery2.cellVoltages`, the cell voltages of each battery of the drones with two batteries, when the log has them: the cells of the second battery were not read. In the CSV, the `BATTERY1.cellVoltageN` and `BATTERY2.cellVoltageN` columns.
- CLI: `--rrd` writes a [Rerun](https://rerun.io) recording of the flight, and `--rerun` opens it in a Rerun viewer, with a layout of the views in a tab per topic: the track on a map and in 3D with the attitude of the aircraft, the direction of its camera and the obstacles detected around it, the sticks, the states of the aircraft (flight mode, automatic actions, return to home, video, RTK, wind…), the events of the app, plots of the frames with the height and battery limits, each battery of the drones with two batteries, the RTK precision of enterprise drones, and the photos of the log in the cameras that took them.

## [0.6.0] - 2026-11-28

This release checks the parser on a corpus of about 200 real logs, from version 1 to 14, decodes many more records and adds them to the frames. It contains breaking changes in the records, the frames, the CSV export and the JS package.

### Breaking changes

#### Records

- `OSD`: `is_gpd_used` is renamed `is_gps_used` and `is_acceletor_over_range` is renamed `is_accelerometer_over_range`; `battery`, which wasn't a battery value, is removed.
- `SmartBattery`: `safe_fly_radius` and `volume_consume`, of unknown meaning, are removed.
- `SmartBatteryDynamic`: `battery_state`, of unknown meaning, is removed: it could exceed the integers of JavaScript (#46).
- `SmartBatteryStatic`, `SmartBatteryDynamic` and `SmartBatterySingleVoltage` are serialized in camelCase, like the other records.
- `OFDM`: `signal_percent` is renamed `signal`: it is a raw value, not a percentage on OcuSync links.
- `AppJoystick`: the sticks are raw `u16` values instead of `f32`.
- `AppGPS`: the latitude and the longitude were swapped.
- `ComponentSerial`: the index of the component is read in `index`, and `component_type` no longer mixes it; `Ssd` and `Gimbal` types are added.
- `Firmware`: the record is a list of `versions`, each with its `sender_type`, `index` and four numbers; `SenderType::None` is removed. Before version 8, the record has another content and is read as unknown.
- `GOBusiness`: the `level` of the messages are `u8`.

#### Frames

- `battery` is the total of all the batteries on aircraft with several batteries; each battery is in `battery1` and `battery2`.
- `camera.isPhoto` is set in one frame per photo, instead of the frames of every camera record holding the photo flag (#48).
- `rc.uplinkSignal` and `rc.downlinkSignal` are percentages on OcuSync links, where the raw value goes up to 90 (#40).
- `home.altitude`, and so `osd.altitude`, come from the GNSS on the aircraft with ground station records (enterprise aircraft), instead of the barometer (#32).
- `home.latitude` and `home.longitude` are no longer set to the out of range value written before the GNSS fix.

#### Details

- `take_off_altitude` is in meters: it was in decimeters.
- `total_distance` is in meters in version 14 logs: it was in kilometers.

#### CSV export

- The columns of the separate batteries, of the RTK, of the sticks and position of the app, of the serial numbers and of the firmware versions are written only when the log has them.
- `OSD.isGPDUsed` and `OSD.isAcceletorOverRange` are renamed `OSD.isGPSUsed` and `OSD.isAccelerometerOverRange`.

#### JS package

- The package is built from the web target of wasm-pack, with the wasm inlined: its file is `dji_log_parser_js.js` instead of `.mjs`, and it has no default export anymore.
- Errors are `Error` objects instead of strings, and invalid keychains throw an error instead of panicking.
- The types use `Symbol.dispose`: TypeScript needs the `esnext` library or `skipLibCheck`.

### Added

#### Records

- Decoded records: `VisionGroup` (obstacle detection and avoidance), `AppJoystick`, `ADSBFlightData` (manned aircraft around the drone), `AircraftInfo` (serial numbers and total flight time), `GroundStationPushData` (positions and geoid height of enterprise aircraft), `FlightControllerCommonOSDField` (battery times), `RTKDifference` (with the QZSS satellites of recent aircraft) and `GOBusiness` (messages of DJI Fly).
- More fields: the wind, the position source, the battery thresholds, the motor fail reason and the control device of the OSD; the mode switch, record button and right dial of the RC; the low and critical warnings of the SmartBattery status; the remaining energy, production date, manufacturer and model of the battery records; the flight counter of the home records; the gimbal type of the recover records.
- Product and drone types of recent aircraft, such as the Mini 3, Mini 5 Pro, Neo, Flip, Air 3S, Mavic 4 Pro, Neo 2, Lito X1 and Matrice 400, with their number of battery cells.

#### Frames

- `vision`: the obstacle avoidance flags and the closest obstacle in each direction.
- `rtk`: the RTK solution, its precision, its satellites and its altitude.
- `serial`: the full serial numbers of the aircraft, the remote controller, the batteries, the cameras, the gimbals and the SSD (#41).
- `firmware`: the firmware versions of the components.
- `osd`: `mileage`, `hSpeed`, `hSpeedMax`, `directionOfTravel`, the wind, the position source, the motor fail reason and the control device.
- `battery`: the flight time left, the return home and landing needs, the warning thresholds and actions, the status and the return home status; the current and temperature of the CenterBattery records.
- `home`: `distance`, `distanceMax` and `aircraftHeadDirection`.
- `rc`: the mode switch, the normalized sticks from -1 to 1 and the failsafe action.
- `app`: the sticks of the aircraft flown from the app, raw and normalized, the position of the mobile device, and the messages of DJI Fly in the tips and warnings.
- `FrameDetails`: `startTime` and `productType`.

#### API

- `DJILog::records_iter` and `DJILog::frames_iter` read the records and the frames one by one, without keeping them in memory.

#### CLI

- `--keychains` reads the keychains from a file, and `--save-keychains` writes the fetched ones, to read a log again offline.
- The Api Key can be given in the `DJI_API_KEY` environment variable.
- When the DJI API rejects the department of the log, the departments of the DJI apps are tried.
- Errors are reported with a message and an exit code instead of a panic.

### Fixed

- Records longer than 255 bytes, up to version 12, whose length overflows its byte.
- Records of types 57, 60, 61, 253 and 254 decrypted with the wrong key, which broke the records that follow them, and records whose decrypted data didn't match their structure.
- Encrypted records shorter than an AES block no longer panic (#43).
- Corrupted logs and keychains return errors instead of panicking.
- The last frame was dropped, and the data of a record cut off at the end of a truncated log was lost.
- Records lost after invalid data and after images cut at their thumbnail, and image markers not followed by an image.
- `SmartBatteryStatic` fields shifted by one byte from version 14 (#49), and SmartBatteryGroup records of 2017 logs.
- Records of versions 1 to 3 shorter than their structure, and app messages of version 7 and later.
- Fixed size strings are read up to their first nul byte, and the serial numbers of the recover records with the length of the record.
- The flight mode switch of the Mavic Pro, and the battery serial numbers of the Inspire 1 (#28).
- The current and the temperature of the batteries of the logs with CenterBattery records were 0.

### Changed

- The records are dispatched on their type instead of trying each structure, which makes the parsing faster.
- The dependencies are updated, including binrw 0.15 and ureq 3.

## [0.5.7] - 2025-04-26

### Added

- The CLI can set the department and the version of the keychain request (`--api-custom-department`, `--api-custom-version`) (#24), and the library can build a keychain request with custom parameters.
- Missing `Department` values.

## [0.5.6] - 2025-03-20

### Fixed

- Invalid department in the keychain request (#20, #21).

### Changed

- The KML altitude mode is absolute (#23).

## [0.5.5] - 2025-02-10

### Added

- Mini 2 SE product type (#18).

## [0.5.4] - 2024-11-03

### Fixed

- Typo in a column header of the CSV export.
- Invalid date format of `CUSTOM.dateTime`.
- `CAMERA.isVideo` not updated (#14).

## [0.5.3] - 2024-09-10

### Fixed

- Flipped coordinates of the KML export (#13).

## [0.5.2] - 2024-08-01

### Added

- Async keychain API, for non-blocking requests.
- Custom endpoints for the keychain API.
- The JS bindings work in browsers.

## [0.5.1] - 2024-07-15

### Changed

- README updates.

## [0.5.0] - 2024-07-15

This version contains breaking changes. It adds normalized frames for an easy analysis, and NodeJS bindings, available on npm: https://www.npmjs.com/package/dji-log-parser-js

### Added

- Normalized frames API, used by the exporters.
- CSV export.
- NodeJS bindings.
- ComponentSerial record.
- GoHome mode and CompassCalibrationState values, and more OSD values.
- Department enum.

### Fixed

- Camera SD card state parsing.
- Parsing of version 1 and 2 logs.

### Changed

- `Info` is renamed `Details` and `RecoverInfo` is renamed `Recover`.
- `s_wave_height` is in meters.

## [0.4.0] - 2024-06-18

### Added

- RCDisplayField record (#7), and raw RC values.
- Matrice 350 RTK and Avata 2 product types.
- Missing cell voltages of the SmartBatteryGroup records.

### Fixed

- Recover the details offset when needed (#8).
- UTF-8 decoding errors, and parsing of the app version.

### Changed

- The API consumes the bytes of the log.

## [0.3.2] - 2024-03-27

### Changed

- README updates.

## [0.3.1] - 2024-03-27

### Added

- KML export.
- A fallback GPS position from the flight track for the extracted images.

### Fixed

- Latitude and longitude conversion of the EXIF metadata of the images (#6).
- NaN values serialized as null in the GeoJSON export (#5).

### Changed

- The workspace is split between the library and the CLI.

## [0.3.0] - 2024-03-20

### Added

- EXIF data in the extracted images, and separate paths for images and thumbnails.

### Fixed

- Malformed JPEG images.
- Details layout of old formats, and details blocks shorter than 400 bytes (#4).

## [0.2.0] - 2024-03-15

### Added

- GeoJSON export (`--geojson`).

### Fixed

- UTF-8 decoding errors (#2).

## [0.1.1] - 2024-01-26

### Added

- Release workflow.

## [0.1.0] - 2024-01-25

First release: a library and a CLI to parse DJI txt logs of all versions, with the XOR and AES decoding, the keychain request to the DJI API, the records of the log, the JSON export and the extraction of the images.
