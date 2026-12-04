//! Keychains requests, without calling the DJI API.

use std::path::PathBuf;

use dji_log_parser::layout::auxiliary::Department;
use dji_log_parser::{DJILog, Error};

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("unable to read {}: {e}", path.display()))
}

#[test]
fn requests_try_the_department_of_the_log_then_the_dji_apps() {
    let parser = DJILog::from_bytes(fixture("v14_mini4pro.txt")).unwrap();
    let request = parser.keychains_request().unwrap();
    let requests = parser.keychains_requests().unwrap();

    let departments: Vec<u8> = requests.iter().map(|request| request.department).collect();
    assert_eq!(departments[0], request.department);
    let mut expected: Vec<u8> = [Department::DJIFly, Department::DJIGO, Department::DJIPilot]
        .map(u8::from)
        .into_iter()
        .filter(|department| *department != request.department)
        .collect();
    expected.insert(0, request.department);
    assert_eq!(departments, expected);

    // Only the department changes
    for other in &requests {
        assert_eq!(other.version, request.version);
        assert_eq!(
            serde_json::to_value(&other.keychains).unwrap(),
            serde_json::to_value(&request.keychains).unwrap()
        );
    }
}

#[test]
fn logs_without_keychains_have_a_single_request() {
    let parser = DJILog::from_bytes(fixture("v11_mavic2.txt")).unwrap();
    let requests = parser.keychains_requests().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].keychains.is_empty());
}

#[test]
fn only_the_invalid_ciphertext_error_rejects_the_department() {
    assert!(Error::ApiError("invalid ciphertext".to_owned()).is_department_rejected());
    assert!(!Error::ApiError("Missing keychain data".to_owned()).is_department_rejected());
    assert!(!Error::ApiKeyError.is_department_rejected());
}
