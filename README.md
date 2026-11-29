# dji-log-parser

[![crates](https://img.shields.io/crates/v/dji-log-parser.svg)](https://crates.io/crates/dji-log-parser)
[![docs.rs](https://docs.rs/dji-log-parser/badge.svg)](https://docs.rs/dji-log-parser)

A library and CLI tool for parsing DJI txt logs with support for all log versions and encryptions.

## Features

- Parse records and extract embedded images from DJI logs
- Normalize records across different log versions for a consistent frame format: position,
  attitude, speeds, batteries, RC, camera, gimbal, obstacle avoidance, RTK, serial numbers and
  firmware versions
- Export frames to CSV for easy analysis
- Generate flight tracks in GeoJSON and KML formats
- Support for all log versions, including encrypted logs (version 13+), checked on a
  [corpus](dji-log-parser/tests/corpus/README.md) of real logs from version 1 to 14
- Read large logs record by record, without keeping them in memory
- JavaScript bindings, for Node and browsers: [dji-log-parser-js](https://www.npmjs.com/package/dji-log-parser-js)

## Encryption in Version 13 and Later

Starting with version 13, log records are AES encrypted and require a specific keychain for decryption. This keychain must be obtained from DJI using their API. An apiKey is necessary to access the DJI API.

Once keychains are retrieved from DJI API, they can be stored along with the original log for further offline use.

### Obtaining an ApiKey

To acquire an apiKey, follow these steps:

1. Visit [DJI Developer Technologies](https://developer.dji.com/user) and log in.
2. Click `CREATE APP`, choose `Open API` as the App Type, and provide the necessary details like `App Name`, `Category`, and `Description`.
3. After creating the app, activate it through the link sent to your email.
4. On your developer user page, find your app's details to retrieve the ApiKey (labeled as the SDK key or App Key).

## Cli Usage

### Installation

[Download](https://github.com/lvauvillier/dji-log-parser/releases) binary from latest release

### Basic usage

```bash
dji-log --api-key __DJI_API_KEY__ DJIFlightRecord.txt > frames.json
```

or with an output arg

```bash
dji-log --api-key __DJI_API_KEY__ --output frames.json DJIFlightRecord.txt
```

The Api Key can also be set in the `DJI_API_KEY` environment variable:

```bash
export DJI_API_KEY=__DJI_API_KEY__
dji-log --output frames.json DJIFlightRecord.txt
```

Keychains can be saved once fetched, to read the log again offline:

```bash
dji-log --save-keychains keychains.json --output frames.json DJIFlightRecord.txt
dji-log --keychains keychains.json --csv frames.csv DJIFlightRecord.txt
```

### Additional Options

- `--raw`: Export raw records instead of normalized frames
- `--images image%d.jpeg`: Extract embedded images
- `--thumbnails thumbnail%d.jpeg`: Extract thumbnails
- `--csv`: Generate a CSV file of frames
- `--kml track.kml`: Generate a KML file of the flight track
- `--geojson track.json`: Generate a GeoJSON file of the flight track
- `--rrd flight.rrd`: Generate a [Rerun](https://rerun.io) recording of the flight
- `--rerun`: Open the flight in a Rerun viewer, started from the `rerun` executable of the PATH

Use `%d` in the images or thumbnails option to specify a sequence.

### Rerun

The Rerun recording has a map of the flight with the heading of the aircraft, the flight in 3D with
its attitude, the direction of its camera and the obstacles detected around it, the states of the
aircraft (flight mode, automatic actions, return to home, motors, video, RTK, wind), the tips and
warnings of the app, the sticks, and plots of the frames (height and its limits, speed, attitude,
gimbal, battery, cells, thresholds and remaining time, signal, GPS, obstacles, RTK precision), on a
`flight_time` and a `time` timeline, in a tab per topic: Flight, Battery, Controls, Navigation and
Details, with a tab for each battery of the drones with two batteries, and a Photos tab with the
photos of the log in the 3D cameras that took them. It opens in the
[Rerun viewer](https://rerun.io/docs/getting-started/installing-viewer) 0.43 or later, native or
[web](https://app.rerun.io):

```bash
dji-log --keychains keychains.json --rrd flight.rrd DJIFlightRecord.txt
rerun flight.rrd
```

### Advanced Options

- `--api-custom-department`: Manually set the department on keychains apis request. Without it,
  the departments of the DJI apps are tried when the one of the log is rejected
- `--api-custom-version`: Manually set the version on keychains apis request

For a complete list of options, run:

```bash
dji-log --help
```

## Library Usage

### Initialization

Initialize a `DJILog` instance from a byte slice to access version information and metadata:

```rust
let parser = DJILog::from_bytes(bytes).unwrap();
```

### Access general data

General data are not encrypted and can be accessed from the parser for all log versions:

```rust
// Print the log version
println!("Version: {:?}", parser.version);

// Print the log details section
println!("Details: {:?}", parser.details);
```

### Retrieve keychains

For logs version 13 and later, keychains must be retrieved from the DJI API to decode the records:

```rust
// Replace `__DJI_API_KEY__` with your actual apiKey
let keychains = parser.fetch_keychains("__DJI_API_KEY__").unwrap();
```

Keychains can be retrieved once, serialized, and stored along with the log file for future offline use:

```rust
std::fs::write("keychains.json", serde_json::to_string(&keychains).unwrap()).unwrap();

let keychains: Vec<Vec<KeychainFeaturePoint>> =
    serde_json::from_slice(&std::fs::read("keychains.json").unwrap()).unwrap();
```

### Accessing Frames

Decrypt frames based on the log file version.

A `Frame` is a standardized representation of log data, normalized across different log versions.
It provides a consistent and easy-to-use format for analyzing and processing DJI log information.

For versions prior to 13:

```rust
let frames = parser.frames(None);
```

For version 13 and later:

```rust
let frames = parser.frames(Some(keychains));
```

Each frame holds the state of the aircraft at an OSD record (about 10 per second), in sections:
`osd`, `gimbal`, `camera`, `rc`, `battery` (with `battery1` and `battery2` on aircraft with
several batteries), `home`, `recover`, `app`, `vision`, `rtk`, `serial`, `firmware` and `custom`.

### Accessing raw Records

Decrypt raw records based on the log file version.
For versions prior to 13:

```rust
let records = parser.records(None);
```

For version 13 and later:

```rust
let records = parser.records(Some(keychains));
```

### Reading large logs

`records_iter` and `frames_iter` read the records and the frames one by one, without keeping them
all in memory:

```rust
let max_height = parser
    .frames_iter(Some(keychains))
    .unwrap()
    .map(|frame| frame.osd.height)
    .fold(0.0, f32::max);
```

For more information, including a more detailed overview of the log format, [visit the documentation](https://docs.rs/dji-log-parser).

## License

dji-log-parser is available under the MIT license. See the [LICENSE](LICENSE) file for more info.
