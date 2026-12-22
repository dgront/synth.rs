use std::io;

use toml::{Table, Value};

use crate::notes::Note;
use crate::settings::DEFAULT_FREQUENCY;

/// Returns an `io::Error` with the `InvalidData` kind and the provided message.
pub(crate) fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Returns the value associated with `key` in `table` as a string slice.
/// If the value is not a string, returns an `io::Error` with the `InvalidData` kind and a respective message.
pub(crate) fn text<'a>(table: &'a Table, key: &str) -> io::Result<&'a str> {
    table.get(key).and_then(Value::as_str)
        .ok_or_else(|| invalid_data(format!("{key} must be a string")))
}

/// Returns the value associated with `key` in `table` as a finite `f64`.
/// If the value is not a finite number, returns an `io::Error` with the `InvalidData` kind and a respective message.
pub(crate) fn number(table: &Table, key: &str) -> io::Result<f64> {
    let value = table.get(key).and_then(|value| {
        value.as_float().or_else(|| value.as_integer().map(|n| n as f64))
    });
    value.filter(|value| value.is_finite())
        .ok_or_else(|| invalid_data(format!("{key} must be a finite number")))
}

/// Reads the frequency in Hz specified in a given `table` by either a note name (e.g., "A4") or a value in Hz.
///
/// If not found, returns the default frequency of 440.0 Hz.
pub(crate) fn read_note(table: &Table, field: &str, hz_field: &str) -> io::Result<f64> {

    match (table.get(field), table.contains_key(hz_field)) {
        (Some(value), false) => value
            .as_str()
            .and_then(Note::parse_frequency)
            .ok_or_else(|| { invalid_data(format!("{field} must be a quoted note with an octave, such as \"A4\"")) }),

        (None, true) => number(table, hz_field),

        (Some(_), true) => Err(invalid_data(format!(
            "specify only one of {field} and {hz_field}"
        ))),

        (None, false) => Ok(DEFAULT_FREQUENCY),
    }
}

pub(crate) fn read_targets(table: &Table, field: &str) -> io::Result<Vec<String>> {
    let Some(value) = table.get(field) else {
        return Ok(Vec::new());
    };
    let targets = value.as_array().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, format!("{field} must be an array"))
    })?;
    targets
        .iter()
        .enumerate()
        .map(|(index, target)| {
            target.as_str().map(str::to_owned).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, format!("{field}[{index}] must be a string"))
            })
        })
        .collect()
}
