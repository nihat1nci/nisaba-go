// Adapted for Nisaba v2 from NEE app.rs at f1b786ca (Apache-2.0).
use crate::{Error, Result, require};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    apples: u16,
    pears: u16,
}

pub(crate) fn inventory_total(bytes: &[u8]) -> Result<u16> {
    // Keep the original typed deserializer, but exclude positional sequences.
    require(
        bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{'),
        Error::Invalid,
    )?;
    let data: Inventory = serde_json::from_slice(bytes)?;
    require(data.apples <= 1000 && data.pears <= 1000, Error::Invalid)?;
    Ok(data.apples + data.pears)
}
