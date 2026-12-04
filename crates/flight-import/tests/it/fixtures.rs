//! Snapshots of the flights of the parser's fixture logs: their summary, metadata, channels,
//! phases and events, to catch any change when the parser or the model changes.

use std::fs;
use std::path::PathBuf;

use flight_import::dji::{DjiImporter, Keychains};
use flight_import::{ImportContext, ImportError, Importer, Needs};
use flight_model::{EventKind, FlightLog};
use serde_json::{json, Value};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dji-log-parser/tests/fixtures")
}

fn import(name: &str) -> FlightLog {
    let bytes = fs::read(fixtures().join(format!("{name}.txt"))).unwrap();
    let keychains: Option<Keychains> = fs::read(fixtures().join(format!("{name}.keychains.json")))
        .ok()
        .map(|data| serde_json::from_slice(&data).unwrap());
    DjiImporter
        .import(&bytes, &ImportContext { keychains })
        .unwrap()
}

/// What a snapshot keeps of a flight
fn digest(log: &FlightLog) -> Value {
    let count = |kind: EventKind| log.events.iter().filter(|e| e.kind == kind).count();
    json!({
        "summary": log.summary,
        "meta": log.meta,
        "frames": log.timeline.len(),
        "gaps": log.timeline.gaps.len(),
        "series": log.series.keys().map(|c| format!("{c:?}")).collect::<Vec<_>>(),
        "states": log.states.iter().map(|(c, s)| {
            (format!("{c:?}"), s.values.iter().map(|v| format!("{} ({:?})", v.label, v.category)).collect::<Vec<_>>())
        }).collect::<std::collections::BTreeMap<_, _>>(),
        "phases": log.phases.iter().map(|(r, p)| format!("{p:?} {:.1}–{:.1}", r.start, r.end)).collect::<Vec<_>>(),
        "events": {
            "tips": count(EventKind::Tip),
            "warnings": count(EventKind::Warning),
            "photos": count(EventKind::Photo),
            "videos": count(EventKind::VideoStart),
            "takeoffs": count(EventKind::Takeoff),
            "landings": count(EventKind::Landing),
        },
    })
}

macro_rules! fixture {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                // Sorted keys: serde_json keeps the insertion order when another crate of the
                // build enables its `preserve_order` feature
                insta::with_settings!({ sort_maps => true }, {
                    insta::assert_json_snapshot!(digest(&import(stringify!($name))));
                });
            }
        )*
    };
}

fixture!(
    v4,
    v8,
    v8_mavic2enterprise,
    v8_mavicpro,
    v8_mavicpro_2017,
    v8_phantom3,
    v9_inspire1,
    v10_phantom4pro,
    v11_mavic2,
    v11_mavic2enterprise,
    v11_spark,
    v14_mini4pro,
);

#[test]
fn encrypted_logs_need_their_keychains() {
    let bytes = fs::read(fixtures().join("v14_mini4pro.txt")).unwrap();
    assert!(matches!(DjiImporter.needs(&bytes), Ok(Needs::Keychains(_))));
    assert!(matches!(
        DjiImporter.import(&bytes, &ImportContext::default()),
        Err(ImportError::NeedsKeychains)
    ));

    let bytes = fs::read(fixtures().join("v10_phantom4pro.txt")).unwrap();
    assert!(matches!(DjiImporter.needs(&bytes), Ok(Needs::Nothing)));
}

#[test]
fn the_importer_is_found_from_the_file() {
    let bytes = fs::read(fixtures().join("v11_spark.txt")).unwrap();
    let importer = flight_import::importer_for("DJIFlightRecord.txt", &bytes[..100]).unwrap();
    assert_eq!(importer.format(), "DJI flight record");
    assert!(flight_import::importer_for("notes.txt", b"hello").is_none());
}

#[test]
fn values_follow_the_model_conventions() {
    for name in ["v10_phantom4pro", "v14_mini4pro"] {
        let log = import(name);
        let yaws = log
            .series(flight_model::Channel::Attitude(flight_model::Angle::Yaw))
            .unwrap();
        assert!(yaws.iter().all(|v| (0.0..360.0).contains(&v)), "{name}");
        // Vertical speed positive up: it agrees with the change of height
        let h = log
            .series(flight_model::Channel::HeightAboveTakeoff)
            .unwrap();
        let v = log.series(flight_model::Channel::VerticalSpeed).unwrap();
        let t = &log.timeline.t;
        let agreement: f64 = (10..t.len())
            .filter(|&i| t[i] - t[i - 10] > 0.0)
            .map(|i| (h.get(i) - h.get(i - 10)) / (t[i] - t[i - 10]) * v.get(i))
            .filter(|x| !x.is_nan())
            .sum();
        assert!(agreement > 0.0, "{name}");
        let s = &log.summary;
        assert!(s.air_time.unwrap() <= s.duration, "{name}");
    }
}
