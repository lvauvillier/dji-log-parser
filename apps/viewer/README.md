# Flight log viewer

The viewer of DJI flight logs, on the desktop and in the browser from the same code (egui).

## Run

On the desktop:

```sh
cargo run -p dji-log-viewer --release
```

The DJI API key set in the settings goes to the system keychain. A debug build (`cargo run` without `--release`) keeps it instead in `dji-api-key.debug`, readable by the user only, in the app's settings folder (`~/Library/Application Support/dji-log-viewer` on macOS): each build is a new binary, which the macOS keychain would ask to allow on every run.

In the browser, with [trunk](https://trunkrs.dev) and the `wasm32-unknown-unknown` target:

```sh
cd apps/viewer
trunk serve            # http://127.0.0.1:8080
trunk build --release --cargo-profile web-release   # the build CI checks, in dist/
```

### Encrypted logs on the web

The DJI API sends no CORS headers, so a browser can't read its answers. The web build asks
`/dji-api/keychains` on its own server, which forwards to
`https://dev.dji.com/openapi/v1/flight-records/keychains`: `trunk serve` does it with the proxy
of `Trunk.toml`. The DJI API also refuses requests whose `Origin` is another site, so that local
relay gives the API's own origin. A deployment needs the same forwarding, without the browser's
`Origin` (a reverse proxy, a small worker, or the server later). On the desktop, the viewer calls
the DJI API directly.

## Checks without a person

On the desktop, three variables open a log and save a screenshot, then quit:

```sh
VIEWER_OPEN=crates/dji-log-parser/tests/fixtures/v11_mavic2.txt VIEWER_AT=10 \
VIEWER_SCREENSHOT=viewer.png cargo run -p dji-log-viewer
```

The screenshot is taken once the log is open, the map drawn and the layout settled. It never reads the system keychain, which would ask to allow each new build: an encrypted log needs `DJI_API_KEY`.

`VIEWER_UNITS` shows the values in other units: `metric` (the default), `kmh` or `imperial`. `VIEWER_BASEMAP` shows the map as `map`, `terrain` (the default) or `satellite`. `VIEWER_THEME` draws the viewer `light`, `dark` or as the `system` (the default). `VIEWER_LAYOUTS` opens layouts made from templates, by name and separated by commas, `empty` for an empty one, the last one open: `flight,charts,empty`. `VIEWER_MAXIMIZE` shows the group of a panel alone in the open layout, by its id: `map`, `telemetry`, `chart_height`… A screenshot run saves neither its choices nor its window size.
