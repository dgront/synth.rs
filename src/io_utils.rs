use std::io;

use toml::Table;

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
