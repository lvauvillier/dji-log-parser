use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use flight_import::dji::{Keychains, KeychainsRequest};
use flight_store::{
    Backend, BoxFuture, Error, FlightId, FlightQuery, Imported, KeychainError, KeychainProvider,
    MemoryBackend, NoKeychains, Pending, Reimport, Source,
};
use pollster::block_on;

fn fixture(name: &str) -> Source {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../dji-log-parser/tests/fixtures")
        .join(name);
    Source {
        name: name.to_owned(),
        bytes: fs::read(path).unwrap(),
    }
}

/// The keychains of the v14 fixture, as the DJI API would give them
struct FixtureKeychains;

impl KeychainProvider for FixtureKeychains {
    fn fetch<'a>(
        &'a self,
        requests: &'a [KeychainsRequest],
    ) -> BoxFuture<'a, Result<Keychains, KeychainError>> {
        Box::pin(async move {
            assert!(!requests.is_empty());
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../dji-log-parser/tests/fixtures/v14_mini4pro.keychains.json");
            Ok(serde_json::from_slice(&fs::read(path).unwrap()).unwrap())
        })
    }
}

#[test]
fn a_flight_is_imported_listed_and_read() {
    let backend = MemoryBackend::new(NoKeychains);

    let imported = block_on(backend.import(fixture("v11_spark.txt"))).unwrap();
    let Imported::Done { flight } = imported else {
        panic!("{imported:?}");
    };

    let rows = block_on(backend.list(FlightQuery::default())).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "v11_spark.txt");
    let summary = rows[0].summary.as_ref().unwrap();
    assert_eq!(summary.takeoffs, Some(1));

    let log = block_on(backend.flight(flight)).unwrap();
    assert_eq!(log.summary, *summary);
    // The backend hands out the flight it holds, without copying it
    let again = block_on(backend.flight(flight)).unwrap();
    assert!(Arc::ptr_eq(&log, &again));
}

#[test]
fn the_same_file_twice_is_a_duplicate() {
    let backend = MemoryBackend::new(NoKeychains);
    let first = block_on(backend.import(fixture("v8_phantom3.txt"))).unwrap();
    let second = block_on(backend.import(fixture("v8_phantom3.txt"))).unwrap();
    let Imported::Done { flight } = first else {
        panic!("{first:?}");
    };
    assert_eq!(second, Imported::Duplicate { of: flight });
    assert_eq!(
        block_on(backend.list(FlightQuery::default()))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn an_encrypted_log_waits_for_a_key_then_is_imported() {
    let backend = MemoryBackend::new(NoKeychains);

    let imported = block_on(backend.import(fixture("v14_mini4pro.txt"))).unwrap();
    let Imported::Pending { flight, reason } = imported else {
        panic!("{imported:?}");
    };
    assert_eq!(reason, Pending::NoKey);
    assert_eq!(
        block_on(backend.flight(flight)).unwrap_err(),
        Error::Pending(flight)
    );
    let rows = block_on(backend.list(FlightQuery::default())).unwrap();
    assert!(rows[0].summary.is_none() && rows[0].pending == Some(Pending::NoKey));

    backend.set_keychains(FixtureKeychains);
    let results = block_on(backend.reimport(Reimport::Pending)).unwrap();

    assert_eq!(results, [Imported::Done { flight }]);
    assert!(block_on(backend.flight(flight)).is_ok());
    // Nothing waits anymore
    assert!(block_on(backend.reimport(Reimport::Pending))
        .unwrap()
        .is_empty());
}

#[test]
fn a_reimport_keeps_the_keychains_it_fetched() {
    let backend = MemoryBackend::new(FixtureKeychains);
    let Imported::Done { flight } = block_on(backend.import(fixture("v14_mini4pro.txt"))).unwrap()
    else {
        panic!("not imported");
    };
    // Without key now: the keychains fetched before are enough
    backend.set_keychains(NoKeychains);
    let results = block_on(backend.reimport(Reimport::Ids(vec![flight]))).unwrap();
    assert_eq!(results, [Imported::Done { flight }]);
}

#[test]
fn unknown_files_and_flights_are_errors() {
    let backend = MemoryBackend::new(NoKeychains);
    let source = Source {
        name: "notes.txt".into(),
        bytes: b"not a log".to_vec(),
    };
    assert_eq!(
        block_on(backend.import(source)).unwrap_err(),
        Error::UnknownFormat("notes.txt".into())
    );
    assert_eq!(
        block_on(backend.flight(FlightId(7))).unwrap_err(),
        Error::NotFound(FlightId(7))
    );
    // Nothing was imported by a newer importer than this one
    assert!(block_on(backend.reimport(Reimport::Outdated))
        .unwrap()
        .is_empty());
}
