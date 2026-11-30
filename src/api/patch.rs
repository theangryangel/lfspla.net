//! JSON Merge Patch (RFC 7396) field semantics.

use serde::{Deserialize, Deserializer};

/// One field of a merge-patch request body.
///
/// Use with `#[serde(default)]`: an omitted field is `Keep`, `null` is `Clear`
/// and any other value is `Set`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Patch<T> {
    #[default]
    Keep,
    Clear,
    Set(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<T>::deserialize(deserializer)?.map_or(Self::Clear, Self::Set))
    }
}
