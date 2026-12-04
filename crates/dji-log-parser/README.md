# dji-log-parser

[![crates](https://img.shields.io/crates/v/dji-log-parser.svg)](https://crates.io/crates/dji-log-parser)
[![docs.rs](https://docs.rs/dji-log-parser/badge.svg)](https://docs.rs/dji-log-parser)

A Rust library for parsing DJI flight logs (`DJIFlightRecord_*.txt`), with support for all log
versions and encryptions.

It is part of [dji-log-toolkit](https://github.com/lvauvillier/dji-log-toolkit), with a CLI that
exports logs to JSON, CSV, GeoJSON, KML and [Rerun](https://rerun.io), and JavaScript bindings.

## Features

- Parse all log versions, from 1 to 14, including encrypted logs (version 13+), checked on a
  [corpus](https://github.com/lvauvillier/dji-log-toolkit/blob/master/crates/dji-log-parser/tests/corpus/README.md)
  of about 200 real logs
- Normalize records across log versions into frames with a consistent format: position,
  attitude, speeds, batteries, RC, camera, gimbal, obstacle avoidance, RTK, serial numbers and
  firmware versions
- Access the raw records and the images embedded in the logs
- Read large logs record by record, without keeping them in memory
- Serialize everything with serde

## Installation

```bash
cargo add dji-log-parser
```

## Usage

### Initialization

Initialize a `DJILog` instance from a byte slice to access version information and metadata:

```rust
let bytes = std::fs::read("DJIFlightRecord.txt").unwrap();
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

### Encrypted logs

For logs version 13 and later, keychains must be retrieved from the DJI API to decode the records,
with an API key: see
[how to obtain one](https://github.com/lvauvillier/dji-log-toolkit/blob/master/docs/encryption.md).

```rust
// Replace `__DJI_API_KEY__` with your actual API key
let keychains = parser.fetch_keychains("__DJI_API_KEY__").unwrap();
```

Keychains can be retrieved once, serialized, and stored along with the log file for future offline
use:

```rust
std::fs::write("keychains.json", serde_json::to_string(&keychains).unwrap()).unwrap();

let keychains: Vec<Vec<KeychainFeaturePoint>> =
    serde_json::from_slice(&std::fs::read("keychains.json").unwrap()).unwrap();
```

### Accessing frames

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

### Accessing raw records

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

For more information, including an overview of the log format,
[visit the documentation](https://docs.rs/dji-log-parser).

## License

dji-log-parser is available under the MIT license. See the
[LICENSE](https://github.com/lvauvillier/dji-log-toolkit/blob/master/LICENSE) file for more info.
