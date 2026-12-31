//! Validated public identifiers for badges and their variants.

use serde::{Deserialize, Serialize};
use std::{borrow::Borrow, fmt, str::FromStr};

/// A badge or variant slug: 1 to 80 lowercase ASCII letters, digits, or hyphens,
/// starting with a letter or digit.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct BadgeSlug(String);

/// Why a candidate badge slug was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "badge and variant ids must contain 1 to 80 lowercase letters, digits or hyphens, starting with a letter or digit: {0:?}"
)]
pub struct BadgeSlugError(String);

impl BadgeSlug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BadgeSlug {
    type Error = BadgeSlugError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let trimmed = value.trim();
        if trimmed.is_empty()
            || trimmed.len() > 80
            || !trimmed.as_bytes()[0].is_ascii_alphanumeric()
            || !trimmed
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(BadgeSlugError(value));
        }
        Ok(Self(if trimmed.len() == value.len() {
            value
        } else {
            trimmed.to_owned()
        }))
    }
}

impl FromStr for BadgeSlug {
    type Err = BadgeSlugError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

impl From<BadgeSlug> for String {
    fn from(value: BadgeSlug) -> Self {
        value.0
    }
}

impl AsRef<str> for BadgeSlug {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for BadgeSlug {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for BadgeSlug {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_badge_slug_shape_and_trims_surrounding_whitespace() {
        assert_eq!(
            "world-record-podium".parse::<BadgeSlug>().unwrap().as_str(),
            "world-record-podium"
        );
        assert_eq!("  mhr  ".parse::<BadgeSlug>().unwrap().as_str(), "mhr");
        for bad in [
            "",
            "   ",
            "-leading",
            "BAD",
            "has_underscore",
            &"a".repeat(81),
        ] {
            assert!(bad.parse::<BadgeSlug>().is_err(), "{bad:?}");
        }
    }
}
