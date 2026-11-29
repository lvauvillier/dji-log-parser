# Getting started

This guide takes you from a flight on your phone to the flight in 3D in the
[Rerun](https://rerun.io) viewer, step by step, with no programming. It takes about 15 minutes the
first time, and a few seconds for the next flights.

You will need:

- the flight log, from the phone, tablet or remote controller that flew the drone
- a computer running Windows, macOS or Linux
- for recent logs, a free DJI developer account (step 4)

## 1. Get the flight log

The DJI apps write a log for each flight, a `.txt` file named like
`DJIFlightRecord_2024-05-12_[14-03-27].txt`. Copy it to your computer.

**Android phone or tablet**: connect it to the computer with a USB cable, allow the file transfer
on the phone, and open its internal storage. The logs are in a `FlightRecord` folder:

| App | Folder |
|---|---|
| DJI Fly | `Android/data/dji.go.v5/files/FlightRecord` |
| DJI GO 4 | `DJI/dji.go.v4/FlightRecord` |
| DJI Pilot 2 | `Android/data/dji.go.v5/files/FlightRecord` or `DJI/com.dji.industry.pilot/FlightRecord` |

Android 11 and later hide the `Android/data` folder from the file manager of the phone: copy the
logs from the computer instead.

**iPhone or iPad**: connect it to the computer with a cable.

- macOS: open the Finder, select the device in the sidebar, then the **Files** tab. Unfold the DJI
  app and drag its `FlightRecords` folder to your computer.
- Windows: open iTunes (or the Apple Devices app), select the device, then **File Sharing**, the DJI
  app, and save its `FlightRecords` folder.

**Remote controller with a screen** (DJI RC, RC 2, RC Pro, smart controllers): connect it to the
computer with a USB cable and look for the same folders as on Android.

The folders change between app versions: if they are empty, search the device for files named
`DJIFlightRecord`. Take the `.txt` files, not the `.DAT` files or the `Logs` folder, which are other
logs.

## 2. Install dji-log

Download the archive of your system from the
[latest release](https://github.com/lvauvillier/dji-log-toolkit/releases/latest):

| System | Archive |
|---|---|
| Windows | `dji-log-x86_64-pc-windows-msvc.zip` |
| macOS (Intel or Apple silicon) | `dji-log-universal-apple-darwin.tar.gz` |
| Linux, x86 64-bit | `dji-log-x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM 64-bit (Raspberry Pi…) | `dji-log-aarch64-unknown-linux-gnu.tar.gz` |

Extract it in a folder of your choice, for example a `dji-log` folder in your documents, and put
your flight logs in the same folder. Then open a terminal in this folder:

- Windows: open the folder in the File Explorer, type `powershell` in the address bar and press
  Enter.
- macOS: right-click the folder in the Finder, then **Services** › **New Terminal at Folder**. If
  the entry is missing, open the Terminal app, type `cd ` with a space, drag the folder onto the
  window and press Enter.
- Linux: right-click in the folder, then **Open in Terminal**.

Check that dji-log runs:

```bash
# Windows
.\dji-log.exe --version

# macOS and Linux
./dji-log --version
```

It prints the version, like `dji-log 0.7.0`. If it doesn't:

- macOS says that the developer cannot be verified: the binary isn't signed by Apple. Allow it with
  `xattr -d com.apple.quarantine dji-log`, then run it again.
- Windows SmartScreen blocks it: click **More info**, then **Run anyway**.
- Linux says `Permission denied`: make it executable with `chmod +x dji-log`.

In the next steps, write `.\dji-log.exe` on Windows where the commands say `./dji-log`.

## 3. Does your log need an API key?

Logs of version 13 and later, written by the recent DJI apps, are encrypted. To decrypt them,
dji-log asks the DJI servers for their keys, with an API key that DJI gives for free.

To know if your log needs one, convert it without a key (replace the name with the one of your
log):

```bash
./dji-log --rrd flight.rrd "DJIFlightRecord_2024-05-12_[14-03-27].txt"
```

- It succeeds and writes `flight.rrd`: your log is not encrypted, skip to [step 6](#6-open-the-flight-in-rerun).
- It says that `an Api Key (--api-key or DJI_API_KEY) or a keychains file (--keychains) is
  required`: your log is encrypted, follow steps 4 and 5.

The quotes around the name of the log are needed: the name has brackets and spaces.

## 4. Get an API key from DJI

You do this once.

1. Go to [DJI Developer](https://developer.dji.com/user), and log in with your DJI account, or
   create one.
2. Click **CREATE APP**. Choose **Open API** as the App Type, and fill in the App Name, Category and
   Description: anything that describes your use, like "Flight log analysis".
3. DJI sends an email with an activation link: open it to activate the app.
4. Back on your developer page, open the details of the app: the API key is the **App Key** (or SDK
   key). Copy it.

The key is personal: don't share it or publish it.

## 5. Convert an encrypted log

Give the key to dji-log, and save the keys of the log in a file, so that you never need to ask
DJI again for this log:

```bash
./dji-log --api-key YOUR_API_KEY --save-keychains keychains.json --rrd flight.rrd "DJIFlightRecord_2024-05-12_[14-03-27].txt"
```

This needs an internet connection. Later, the same log can be converted offline with the saved
keys:

```bash
./dji-log --keychains keychains.json --rrd flight.rrd "DJIFlightRecord_2024-05-12_[14-03-27].txt"
```

Keep a `keychains.json` per log, named after it: the keys of a log don't decrypt the others.

To avoid typing the API key for each log, put it in the `DJI_API_KEY` environment variable of the
terminal, then leave out `--api-key`:

```bash
# Windows (PowerShell)
$env:DJI_API_KEY = "YOUR_API_KEY"

# macOS and Linux
export DJI_API_KEY=YOUR_API_KEY
```

## 6. Open the flight in Rerun

`flight.rrd` is a recording of the flight, opened by the Rerun viewer. Two ways:

**In the browser, nothing to install**: open [app.rerun.io](https://app.rerun.io) and drag
`flight.rrd` onto the page. The file stays on your computer: it isn't uploaded.

**In the Rerun app**, smoother for long flights: download the viewer of your system from the
[Rerun 0.43.2 release](https://github.com/rerun-io/rerun/releases/tag/0.43.2), the
`rerun-cli-0.43.2-…` file of your system (`aarch64-apple-darwin` for macOS on Apple silicon,
`x86_64-pc-windows-msvc.exe` for Windows, `x86_64-unknown-linux-gnu` for Linux; there is none for
Intel Macs, use the browser or `pip` instead). Rename it
`rerun` (`rerun.exe` on Windows), put it in the folder of dji-log, and on macOS and Linux make it
executable with `chmod +x rerun`. Then:

```bash
./rerun flight.rrd
```

If Python is installed, `pip install rerun-sdk==0.43.2` installs the same viewer, as a `rerun`
command available from any folder. dji-log can then open the flight directly, without writing a
file:

```bash
./dji-log --keychains keychains.json --rerun "DJIFlightRecord_2024-05-12_[14-03-27].txt"
```

## 7. Explore the flight

The flight plays from the start. The bar at the bottom is the timeline: pause with the button on
the left, and click or drag in the bar to move in the flight. Every view follows the time cursor.

The tabs at the top group the views by topic:

- **Flight**: the flight in 3D with the attitude of the aircraft and the direction of its camera,
  the map, the sticks, the states of the aircraft, and plots of the height, speed, attitude and
  distance
- **Battery**: charge level, cells, voltage, current, temperature and remaining time, with a tab for
  each battery of the drones with two batteries
- **Photos**: the photos of the log, in the 3D cameras that took them (logs with photos only)
- **Controls**: the sticks and the gimbal
- **Navigation**: GPS, signal, altitude, obstacles, and the RTK precision of enterprise drones
- **Details**: the aircraft, its serial numbers and firmware versions, the totals of the flight,
  and the tips and warnings of the app

In the 3D view, drag to rotate, scroll to zoom, and double-click to reset the camera. In the plots,
scroll to zoom and drag to move.

Not sure what to expect? Open one of the [demos](../README.md#try-it-in-your-browser) first.

## Other exports

The same command writes other files, alone or together:

```bash
./dji-log --keychains keychains.json --csv flight.csv --kml flight.kml --rrd flight.rrd "DJIFlightRecord_2024-05-12_[14-03-27].txt"
```

- `--csv flight.csv`: a table of the flight, about 10 rows per second, to open in a spreadsheet
- `--kml flight.kml`: the track, to open in Google Earth
- `--geojson flight.json`: the track, for GIS tools
- `--images photo%d.jpeg`: the photos stored in the log (`%d` is replaced by their number)
- `--output flight.json`: all the data in JSON

See the [CLI README](../dji-log-cli/README.md) for all the options.

## Troubleshooting

| Message | Fix |
|---|---|
| `unable to read …: No such file or directory` | The name of the log is wrong, or it isn't in the folder of the terminal. Put quotes around it, and check its name with `dir` (Windows) or `ls` (macOS, Linux) |
| `Invalid Api Key` | The key is wrong or the app isn't activated yet: check the activation email and copy the App Key again |
| `Network connection error` | The DJI servers can't be reached: check the internet connection, or use a saved `keychains.json` |
| `invalid keychains in keychains.json` | The keys file belongs to another log, or was edited: fetch the keys again with `--api-key` |
| The Rerun viewer doesn't open the recording, or warns about its version | The viewer is older than 0.43: install Rerun 0.43.2 or later |
| `--rerun` fails to start the viewer | `rerun` isn't a command of the terminal: install it with `pip`, or open the `.rrd` file with the viewer as in step 6 |

Something else? [Open an issue](https://github.com/lvauvillier/dji-log-toolkit/issues) with the
message, and the version of the log if you know it.
