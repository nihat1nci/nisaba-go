// Adapted for Nisaba v2 from NEE contracts.rs at f1b786ca (Apache-2.0).
use crate::{Error, Result, require};
use serde::{Deserialize, Serialize};
macro_rules! identifier {
    ($name:ident,$predicate:expr) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);
        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(s: String) -> Result<Self> {
                require(($predicate)(&s), Error::Invalid)?;
                Ok(Self(s))
            }
        }
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
identifier!(ProjectId, |s: &str| hex(s, 32));
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct V1;
impl TryFrom<u8> for V1 {
    type Error = Error;
    fn try_from(n: u8) -> Result<Self> {
        require(n == 1, Error::Unsupported)?;
        Ok(V1)
    }
}
impl From<V1> for u8 {
    fn from(_: V1) -> Self {
        1
    }
}
