//! The flights of the corpus of the parser (see its `tests/corpus/README.md`): run the parser's
//! corpus test first, which downloads the logs and their keychains into the cache.
//!
//! ```sh
//! cargo test -p flight-import --release -- --ignored --nocapture corpus
//! ```
//!
//! Checks relations every flight must keep, and writes the summaries to `flights.json` in the
//! cache: the corpus logs aren't part of the repository, so neither are their snapshots.

use std::env;
use std::fs;
use std::path::PathBuf;

use flight_import::dji::{DjiImporter, Keychains};
use flight_import::{ImportContext, Importer};
use serde_json::{json, Value};

fn cache() -> PathBuf {
    env::var_os("DJI_LOG_CORPUS_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/dji-log-corpus"),
        PathBuf::from,
    )
}

#[test]
#[ignore = "needs the corpus cache"]
fn corpus() {
    let cache = cache();
    let sources: Vec<Value> = serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../dji-log-parser/tests/corpus/sources.json"),
        )
        .unwrap(),
    )
    .unwrap();

    let mut flights = Vec::new();
    let mut failures = Vec::new();
    let mut skipped = 0;
    for source in &sources {
        let name = source["name"].as_str().unwrap();
        let Ok(bytes) = fs::read(cache.join("logs").join(name)) else {
            skipped += 1;
            continue;
        };
        let keychains: Option<Keychains> =
            fs::read(cache.join("keychains").join(format!("{name}.json")))
                .ok()
                .map(|data| serde_json::from_slice(&data).unwrap());
        let log = match DjiImporter.import(&bytes, &ImportContext { keychains }) {
            Ok(log) => log,
            Err(flight_import::ImportError::NeedsKeychains) => {
                skipped += 1;
                continue;
            }
            Err(error) => {
                failures.push(format!("{name}: {error}"));
                continue;
            }
        };

        let s = &log.summary;
        let mut check = |ok: bool, what: &str| {
            if !ok {
                failures.push(format!("{name}: {what}"));
            }
        };
        check(s.duration >= 0.0, "negative duration");
        check(
            s.air_time.is_none_or(|a| a <= s.duration + 1e-6),
            "air time over the duration",
        );
        check(
            s.air_time.is_none_or(|a| a == 0.0) == (s.takeoffs == Some(0)) || s.takeoffs.is_none(),
            "air time without takeoff",
        );
        check(
            s.max_descent_speed.is_none_or(|v| v > 0.0),
            "descent speed not positive",
        );
        check(
            s.charge_used.is_none_or(|c| (-100.0..=100.0).contains(&c)),
            "charge used out of range",
        );
        check(
            s.lowest_cell_voltage.is_none_or(|v| v > 0.0 && v < 5.0),
            "cell voltage out of range",
        );
        if let Some(area) = s.area {
            check(
                area.south <= area.north && area.west <= area.east,
                "area inverted",
            );
        }

        flights
            .push(json!({ "name": name, "version": log.meta.source.format_version, "summary": s }));
    }

    fs::write(
        cache.join("flights.json"),
        serde_json::to_vec_pretty(&flights).unwrap(),
    )
    .unwrap();
    let takeoffs = |n: u32| {
        flights
            .iter()
            .filter(|f| f["summary"]["takeoffs"] == n)
            .count()
    };
    println!(
        "{} flights, {skipped} skipped; takeoffs: 0 → {}, 1 → {}, 2+ → {}",
        flights.len(),
        takeoffs(0),
        takeoffs(1),
        flights
            .iter()
            .filter(|f| f["summary"]["takeoffs"].as_u64().is_some_and(|n| n >= 2))
            .count(),
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
