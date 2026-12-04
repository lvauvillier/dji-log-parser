# Flight log viewer

The viewer of DJI flight logs, on the desktop and in the browser from the same code (egui).

## Run

On the desktop:

```sh
cargo run -p dji-log-viewer --release
```

In the browser, with [trunk](https://trunkrs.dev) and the `wasm32-unknown-unknown` target:

```sh
cd apps/viewer
trunk serve            # http://127.0.0.1:8080
trunk build --release --cargo-profile web-release   # the build CI checks, in dist/
```

## Checks without a person

On the desktop, three variables open a log and save a screenshot, then quit:

```sh
VIEWER_OPEN=crates/dji-log-parser/tests/fixtures/v11_mavic2.txt VIEWER_AT=10 \
VIEWER_SCREENSHOT=viewer.png cargo run -p dji-log-viewer
```

The screenshot is taken once the log is open and the layout has settled.
