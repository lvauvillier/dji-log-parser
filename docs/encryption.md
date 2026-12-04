# Encrypted logs (version 13 and later)

Starting with version 13, log records are AES encrypted and require keychains to be decrypted.
The keychains are obtained from the DJI API, which requires an API key. The details of the log
(aircraft, dates, totals…) are not encrypted and can be read without keychains.

Logs before version 13 don't need an API key.

## Obtaining an API key

1. Visit [DJI Developer Technologies](https://developer.dji.com/user) and log in.
2. Click `CREATE APP`, choose `Open API` as the App Type, and provide the necessary details like
   `App Name`, `Category`, and `Description`.
3. After creating the app, activate it through the link sent to your email.
4. On your developer user page, find your app's details to retrieve the API key (labeled as the
   SDK key or App Key).

## Keeping the keychains for offline use

The keychains of a log only need to be fetched once: they can be stored along with the log, to
read it again offline.

- CLI: `--save-keychains keychains.json` writes them when they are fetched, and
  `--keychains keychains.json` reads them instead of calling the DJI API. See the
  [CLI README](../apps/cli/README.md#encrypted-logs).
- Rust: the keychains returned by `fetch_keychains` are serializable with serde. See the
  [library README](../crates/dji-log-parser/README.md#encrypted-logs).
- JavaScript: `fetchKeychains` returns plain objects that can be stored as JSON. See the
  [npm package README](../crates/dji-log-parser-js/README.pkg.md#retrieve-keychains).

## Department and version of the request

The keychains request sends the department (the DJI app that wrote the log) and the version of
the log. The DJI API rejects the department of some logs, such as those written by apps built on
the DJI Mobile SDK (Litchi, DroneDeploy, Dronelink…): the departments of the DJI apps (DJI Fly,
DJI GO and DJI Pilot) are then tried, by the CLI, by `fetch_keychains` and `fetch_keychains_async`
in the library, and by `fetchKeychains` in JavaScript. The requests tried are given by
`keychains_requests` in the library.

Both can be forced, without trying other departments: `--api-custom-department` and
`--api-custom-version` in the CLI, `keychains_request_with_custom_params` in the library.
