//! A name reserved by ADR-0048, refused at its line as "not yet supported" rather than as unknown

use serde::{Deserialize, Deserializer, de::Error as _};

pub(crate) enum Unsupported {}

impl<'de> Deserialize<'de> for Unsupported {
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(D::Error::custom("not yet supported"))
    }
}
