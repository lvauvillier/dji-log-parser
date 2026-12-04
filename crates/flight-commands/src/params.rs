//! Reading parameters, leniently: models often send numbers as strings ("12.5").

use serde_json::Value;

use crate::{CommandError, ErrorCode};

fn invalid(name: &str, expected: &str) -> CommandError {
    CommandError::new(
        ErrorCode::InvalidParams,
        format!("`{name}` must be {expected}"),
    )
}

/// A number, also from a string
pub(crate) fn number(params: &Value, name: &str) -> Result<Option<f64>, CommandError> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_f64()),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| invalid(name, "a number")),
        Some(_) => Err(invalid(name, "a number")),
    }
}

pub(crate) fn required_number(params: &Value, name: &str) -> Result<f64, CommandError> {
    number(params, name)?.ok_or_else(|| invalid(name, "given"))
}

pub(crate) fn integer(params: &Value, name: &str) -> Result<Option<u64>, CommandError> {
    match number(params, name)? {
        None => Ok(None),
        Some(n) if n >= 0.0 && n.fract() == 0.0 => Ok(Some(n as u64)),
        Some(_) => Err(invalid(name, "a whole number")),
    }
}

pub(crate) fn string<'a>(params: &'a Value, name: &str) -> Result<Option<&'a str>, CommandError> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(invalid(name, "a string")),
    }
}

pub(crate) fn required_string<'a>(params: &'a Value, name: &str) -> Result<&'a str, CommandError> {
    string(params, name)?.ok_or_else(|| invalid(name, "given"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_may_come_as_strings() {
        let params = json!({ "t": "12.5", "n": 3, "bad": "x", "neg": -1 });
        assert_eq!(number(&params, "t").unwrap(), Some(12.5));
        assert_eq!(number(&params, "missing").unwrap(), None);
        assert_eq!(integer(&params, "n").unwrap(), Some(3));
        assert!(number(&params, "bad").is_err());
        assert!(integer(&params, "neg").is_err());
        assert!(required_number(&params, "missing").is_err());
    }
}
