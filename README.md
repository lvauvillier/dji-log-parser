# dji-log-toolkit

[![crates](https://img.shields.io/crates/v/dji-log-parser.svg)](https://crates.io/crates/dji-log-parser)
[![docs.rs](https://docs.rs/dji-log-parser/badge.svg)](https://docs.rs/dji-log-parser)
[![npm](https://img.shields.io/npm/v/dji-log-parser-js.svg)](https://www.npmjs.com/package/dji-log-parser-js)

dji-log-toolkit is a set of tools to read DJI flight logs and replay the flights, for data
analysis, forensics, incident investigation or flight review. It supports every log version, from
the Phantom 3 and Inspire 1 to the latest drones, encrypted logs included.

It consists of a command line tool for everyone, and two parsers, in Rust and JavaScript, for
developers.

**Command line tool**

| Tool | Role | Get it |
|---|---|---|
| **[dji‑log](apps/cli/README.md)** | Exports a log to JSON, CSV, KML, GPX, GeoJSON, images, or a Rerun recording to replay the flight | [Binaries](https://github.com/lvauvillier/dji-log-toolkit/releases)<br>Windows, macOS, Linux |

**Parsers**

| Library | Role | Get it |
|---|---|---|
| **[dji‑log‑parser](crates/dji-log-parser/README.md)** | Decodes the logs into normalized frames: position, attitude, speeds, batteries, RC, camera, gimbal, obstacle avoidance, RTK… | [crates.io](https://crates.io/crates/dji-log-parser)<br>Rust |
| **[dji‑log‑parser‑js](crates/dji-log-parser-js/README.pkg.md)** | The Rust parser for Node and browsers, in WebAssembly, with TypeScript types | [npm](https://www.npmjs.com/package/dji-log-parser-js)<br>JavaScript |

## Example: data analysis in the Rerun viewer

The CLI writes a recording of the flight for [Rerun](https://rerun.io), an open-source viewer for
3D and time-series data: the flight in 3D, the map, the batteries, the sticks, the photos and the
events of the app, all following one timeline.

[![A flight in the Rerun viewer](docs/images/rerun-flight.jpg)](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fphantom4pro.rrd)

### Try it in your browser

Real flights exported with `dji-log --rrd`, ready to explore in the [Rerun](https://rerun.io) web
viewer: no install, one click.

| Demo | Flight | What to look at |
|---|---|---|
| **[▶&nbsp;Try&nbsp;it](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fphantom4pro.rrd)** | **Phantom 4 Pro**<br>16 min, 2.7 km | the flight in 3D and on the map, obstacle avoidance, photos |
| **[▶&nbsp;Try&nbsp;it](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd)** | **Inspire 2**<br>16 min, 4 km | two batteries side by side, photos in the cameras that took them |
| **[▶&nbsp;Try&nbsp;it](https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fspark.rrd)** | **Spark**<br>13 min | ActiveTrack and the virtual sticks of the app, tips and warnings, return to home on low battery |

<table>
  <tr>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd"><img src="docs/images/rerun-photos.jpg" alt="Photos tab"></a></td>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Finspire2.rrd"><img src="docs/images/rerun-battery.jpg" alt="Battery tab"></a></td>
    <td><a href="https://app.rerun.io/version/0.43.2/?url=https%3A%2F%2Fraw.githubusercontent.com%2Flvauvillier%2Fdji-log-toolkit%2Fdemos%2Fspark.rrd"><img src="docs/images/rerun-details.jpg" alt="Details tab"></a></td>
  </tr>
</table>

The logs of the demos come from the
[VTO Drone Forensics Program](https://cfreds-archive.nist.gov/drone-images.html) dataset (MIT).

## Features

- **All log versions**, from 1 to 14, checked on a [corpus](crates/dji-log-parser/tests/corpus/README.md)
  of about 200 real logs
- **Encrypted logs** (version 13+), with the keychains fetched from the DJI API and saved for
  offline use
- **Normalized frames**, the same for all versions, about 10 per second: position, attitude,
  speeds, batteries and their cells, RC, camera, gimbal, obstacle avoidance, RTK, tips and warnings
  of the app
- **Raw records**, for the data the frames don't hold
- **Aircraft details**: model, serial numbers of the components, firmware versions, totals of the
  flight
- **Exports** to JSON, CSV, GeoJSON, KML and GPX
- **Photos and thumbnails** embedded in the logs, extracted with their GPS position in EXIF
- **Rerun recordings**: the flight in 3D, the map, the batteries, the sticks, the photos and the
  events of the app on one timeline
- **Large logs** read record by record, without keeping them in memory
- **Rust, Node and browsers**: the parser runs natively or in WebAssembly, with TypeScript types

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

See the [CLI README](apps/cli/README.md).

### Rust

```bash
cargo add dji-log-parser
```

```rust
let parser = DJILog::from_bytes(std::fs::read("DJIFlightRecord.txt")?)?;
let frames = parser.frames(None)?;
```

See the [library README](crates/dji-log-parser/README.md) and the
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

See the [npm package README](crates/dji-log-parser-js/README.pkg.md).

## Encrypted logs

Logs version 13 and later need an API key from DJI to be decrypted: see
[how to obtain one](docs/encryption.md).

## Supported aircraft

The corpus has logs of the Phantom 3, 4 and 4 Pro, Inspire 1 and 2, Spark, Mavic Pro, Air, Air 2S,
2, 2 Enterprise, 3 Enterprise and 4 Pro, Mini 2, 4 Pro and 5 Pro, Neo 2, Matrice 30, 350 RTK and
600 Pro, among others. Logs of other aircraft are read as well, as long as their log version is
supported.

## License

dji-log-toolkit is available under the MIT license. See the [LICENSE](LICENSE) file for more info.
