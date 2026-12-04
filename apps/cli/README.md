# dji-log

A command line tool to read DJI flight logs (`DJIFlightRecord_*.txt`) and export them to JSON,
CSV, GeoJSON, KML, GPX, images and [Rerun](https://rerun.io) recordings. It supports all log versions,
including encrypted logs (version 13+).

It is built on the [dji-log-parser](../../crates/dji-log-parser/README.md) library.

First time? Follow the [step-by-step guide](../../docs/getting-started.md): from the log on your phone
to the flight in the Rerun viewer.

## Installation

[Download](https://github.com/lvauvillier/dji-log-toolkit/releases) the binary of the latest
release, or build it from the sources:

```bash
cargo install --git https://github.com/lvauvillier/dji-log-toolkit dji-log-cli
```

## Basic usage

```bash
dji-log DJIFlightRecord.txt > frames.json
```

or with an output arg:

```bash
dji-log --output frames.json DJIFlightRecord.txt
```

The output is the list of normalized frames, about 10 per second: position, attitude, speeds,
batteries, RC, camera, gimbal, obstacle avoidance, RTK, serial numbers and firmware versions.
`--raw` exports the raw records instead.

## Encrypted logs

Logs version 13 and later need an API key to fetch their keychains from the DJI API: see
[how to obtain one](../../docs/encryption.md).

```bash
dji-log --api-key __DJI_API_KEY__ --output frames.json DJIFlightRecord.txt
```

The API key can also be set in the `DJI_API_KEY` environment variable:

```bash
export DJI_API_KEY=__DJI_API_KEY__
dji-log --output frames.json DJIFlightRecord.txt
```

Keychains can be saved once fetched, to read the log again offline:

```bash
dji-log --save-keychains keychains.json --output frames.json DJIFlightRecord.txt
dji-log --keychains keychains.json --csv frames.csv DJIFlightRecord.txt
```

## Exports

Several exports can be written in one run:

| Option | Output |
|---|---|
| `-o, --output frames.json` | Frames in JSON. Without this option, they go to stdout when no other export is given |
| `-r, --raw` | Raw records instead of frames in the JSON output |
| `-c, --csv frames.csv` | Frames in CSV, one column per field |
| `-g, --geojson track.json` | Flight track in GeoJSON, with the details of the flight and the date and time of each position (`coordTimes`) |
| `-k, --kml track.kml` | Flight track in KML |
| `--gpx track.gpx` | Flight track in GPX, with the date, time and speed of each point: to geotag photos and videos, or for mapping and video overlay tools |
| `-i, --images image%d.jpeg` | Images embedded in the log |
| `-t, --thumbnails thumbnail%d.jpeg` | Thumbnails embedded in the log |
| `--rrd flight.rrd` | [Rerun](https://rerun.io) recording of the flight |
| `--rerun` | Open the flight in a Rerun viewer |

Use `%d` in the images or thumbnails option to specify a sequence.

```bash
dji-log --keychains keychains.json --csv frames.csv --kml track.kml --images image%d.jpeg DJIFlightRecord.txt
```

## Rerun

`--rrd` writes a recording of the flight, which opens in the
[Rerun viewer](https://rerun.io/docs/getting-started/installing-viewer) 0.43 or later, native or
[web](https://app.rerun.io). `--rerun` opens it directly, in a viewer started from the `rerun`
executable of the PATH.

```bash
dji-log --keychains keychains.json --rrd flight.rrd DJIFlightRecord.txt
rerun flight.rrd
```

![A flight in the Rerun viewer](../../docs/images/rerun-flight.jpg)

See the [demos](../../README.md#try-it-in-your-browser) to open recordings in your browser.

The recording has two timelines, `flight_time` and `time`, and a tab per topic:

| Tab | Content |
|---|---|
| Flight | The flight in 3D with the attitude of the aircraft, the direction of its camera and the obstacles detected around it, the map with its heading, the sticks, the states of the aircraft (flight mode, automatic actions, return to home, motors, video, RTK, wind), and plots of the height and its limits, speed, attitude and distance |
| Battery | Charge level, cells, voltage, current, temperature, capacity and remaining time, with the thresholds; on drones with two batteries, the batteries side by side, and a `Battery 1` and `Battery 2` tab |
| Photos | The photos of the log, with the 3D cameras that took them and their places on the map (logs with photos) |
| Controls | Sticks and gimbal |
| Navigation | GPS, signal, altitude, height, obstacles, and the RTK precision of enterprise drones |
| Details | Details of the log, and the tips and warnings of the app |

## Advanced options

- `--api-custom-department`: manually set the department of the keychains request. Without it,
  the departments of the DJI apps are tried when the one of the log is rejected
- `--api-custom-version`: manually set the version of the keychains request

For a complete list of options, run:

```bash
dji-log --help
```

## License

dji-log is available under the MIT license. See the [LICENSE](../../LICENSE) file for more info.
