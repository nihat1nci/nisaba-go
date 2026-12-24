// Adapted for Nisaba v2 from NEE config.rs at f1b786ca (Apache-2.0).
use crate::{Error, Result, files, require};
use serde::{Deserialize, Serialize};
use std::path::Path;
macro_rules! section {
    ($name:ident { $($field:ident: $ty:ty = $default:expr),* $(,)? }) => {
        #[derive(Debug,Serialize,Deserialize,Clone,PartialEq,Eq)]
        #[serde(default,deny_unknown_fields)]
        pub struct $name { $(pub $field:$ty,)* }
        impl Default for $name {
            fn default()->Self {Self {$($field:$default,)*}}
        }
    }
}
section!(Security {
    network: String = "deny".into(),
    require_write_approval: bool = true
});
section!(Execution {
    timeout_ms: u32 = 2000,
    max_frame_bytes: u32 = 65536,
    max_files: u8 = 12
});
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub schema: crate::V1,
    pub security: Security,
    pub execution: Execution,
}
impl Config {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        require(bytes.len() <= 4096, Error::Limit)?;
        let text = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
        // Serde also accepts positional arrays for derived structs. Section
        // entries must be named, even when an array matches the field order.
        let table: toml::Table = toml::from_str(text).map_err(|_| Error::Invalid)?;
        require(
            table
                .iter()
                .all(|(key, value)| key == "schema" || value.is_table()),
            Error::Invalid,
        )?;
        let cfg: Self = table.try_into().map_err(|_| Error::Invalid)?;
        require(cfg.security == Security::default(), Error::Denied)?;
        require(
            (1..=30_000).contains(&cfg.execution.timeout_ms)
                && (4096..=65536).contains(&cfg.execution.max_frame_bytes)
                && (1..=12).contains(&cfg.execution.max_files),
            Error::Invalid,
        )?;
        Ok(cfg)
    }
    pub(crate) fn load(root: &Path) -> Result<Self> {
        Self::parse(&files::optional(&root.join("nisaba.toml"))?)
    }
}
