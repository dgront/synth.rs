use std::io;

use toml::Table;

use crate::notes::Note;

pub(crate) fn read_note(table: &Table, field: &str, hz_field: &str) -> io::Result<Option<f64>> {
    let Some(value) = table.get(field) else {
        return Ok(None);
    };
    if table.contains_key(hz_field) {
        let message = format!("specify only one of {field} and {hz_field}");
        return Err(io::Error::new(io::ErrorKind::InvalidData, message));
    }
    value.as_str().and_then(Note::parse_frequency).map(Some).ok_or_else(|| {
        let message = format!("{field} must be a quoted note with an octave, such as \"A4\"");
        io::Error::new(io::ErrorKind::InvalidData, message)
    })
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
