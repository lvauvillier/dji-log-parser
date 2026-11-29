# dji-log-toolkit

[![crates](https://img.shields.io/crates/v/dji-log-parser.svg)](https://crates.io/crates/dji-log-parser)
[![docs.rs](https://docs.rs/dji-log-parser/badge.svg)](https://docs.rs/dji-log-parser)
[![npm](https://img.shields.io/npm/v/dji-log-parser-js.svg)](https://www.npmjs.com/package/dji-log-parser-js)

A toolkit to read, export and explore DJI flight logs (`DJIFlightRecord_*.txt`): all log versions,
from the Phantom 3 and Inspire 1 to the latest drones, including encrypted logs.

[![A flight in the Rerun viewer](docs/images/rerun-flight.jpg)](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fphantom4pro.rrd)

### Try it in your browser

Real flights exported with `dji-log --rrd`, ready to explore in the [Rerun](https://rerun.io) web
viewer: no install, one click.

| Flight | What to look at | |
|---|---|---|
| **Phantom 4 Pro**<br>16 min, 2.7 km | The flight in 3D and on the map, obstacle avoidance, photos | [![Try it](https://img.shields.io/badge/%E2%96%B6%20Try%20it-2ea44f?style=for-the-badge)](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fphantom4pro.rrd) |
| **Inspire 2**<br>16 min, 4 km | Two batteries side by side, photos in the cameras that took them | [![Try it](https://img.shields.io/badge/%E2%96%B6%20Try%20it-2ea44f?style=for-the-badge)](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd) |
| **Spark**<br>13 min | ActiveTrack and the virtual sticks of the app, tips and warnings, return to home on low battery | [![Try it](https://img.shields.io/badge/%E2%96%B6%20Try%20it-2ea44f?style=for-the-badge)](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fspark.rrd) |

<table>
  <tr>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd"><img src="docs/images/rerun-photos.jpg" alt="Photos tab"></a></td>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd"><img src="docs/images/rerun-battery.jpg" alt="Battery tab"></a></td>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fspark.rrd"><img src="docs/images/rerun-details.jpg" alt="Details tab"></a></td>
  </tr>
</table>

The logs of the demos come from the
[VTO Drone Forensics Program](https://cfreds-archive.nist.gov/drone-images.html) dataset (MIT).

## What you can do

| | |
|---|---|
| **Read** | All log versions, from 1 to 14, including encrypted logs (version 13+) with keychains that can be kept for offline use. Large logs are read record by record |
| **Normalize** | One frame format for all versions, about 10 per second: position, attitude, speeds, batteries and their cells, RC, camera, gimbal, obstacle avoidance, RTK, tips and warnings of the app, serial numbers and firmware versions |
| **Export** | JSON (frames or raw records), CSV, GeoJSON and KML tracks, photos and thumbnails embedded in the logs |
| **Explore** | A [Rerun](https://rerun.io) recording of the flight: the flight in 3D with the attitude, the camera and the obstacles, the map, the states of the aircraft, the events of the app, and plots of the frames, in a tab per topic |
| **Integrate** | A Rust library, and JavaScript bindings for Node and browsers, with TypeScript types |

The parser is checked on a [corpus](dji-log-parser/tests/corpus/README.md) of about 200 real logs,
from version 1 to 14.

## Getting started

New to the command line? The [step-by-step guide](docs/getting-started.md) goes from the log on
your phone to the flight in the Rerun viewer, including the DJI API key.

### Command line

[Download](https://github.com/lvauvillier/dji-log-toolkit/releases) the `dji-log` binary of the
latest release, then:

```bash
dji-log --csv frames.csv --kml track.kml DJIFlightRecord.txt
dji-log --rrd flight.rrd DJIFlightRecord.txt && rerun flight.rrd
```

See the [CLI README](dji-log-cli/README.md).

### Rust

```bash
cargo add dji-log-parser
```

```rust
let parser = DJILog::from_bytes(std::fs::read("DJIFlightRecord.txt")?)?;
let frames = parser.frames(None)?;
```

See the [library README](dji-log-parser/README.md) and the
[documentation](https://docs.rs/dji-log-parser).

### JavaScript

```bash
npm install dji-log-parser-js
```

```js
import { DJILog } from "dji-log-parser-js";

const parser = new DJILog(buffer);
const frames = parser.frames();
```

See the [npm package README](dji-log-parser-js/README.pkg.md).

## Encrypted logs

Logs version 13 and later need an API key from DJI to be decrypted: see
[how to obtain one](docs/encryption.md).

## Projects

| Project | Description | Published |
|---|---|---|
| [dji-log-parser](dji-log-parser/README.md) | The Rust library | [crates.io](https://crates.io/crates/dji-log-parser) |
| [dji-log-cli](dji-log-cli/README.md) | The `dji-log` command line tool | [GitHub releases](https://github.com/lvauvillier/dji-log-toolkit/releases) |
| [dji-log-parser-js](dji-log-parser-js/README.pkg.md) | The JavaScript bindings, in WebAssembly | [npm](https://www.npmjs.com/package/dji-log-parser-js) |

## Supported aircraft

The corpus has logs of the Phantom 3, 4 and 4 Pro, Inspire 1 and 2, Spark, Mavic Pro, Air, Air 2S,
2, 2 Enterprise, 3 Enterprise and 4 Pro, Mini 2, 4 Pro and 5 Pro, Neo 2, Matrice 30, 350 RTK and
600 Pro, among others. Logs of other aircraft are read as well, as long as their log version is
supported.

## License

dji-log-toolkit is available under the MIT license. See the [LICENSE](LICENSE) file for more info.
