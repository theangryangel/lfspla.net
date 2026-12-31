//! Validated filenames for uploaded `.spr` hotlap replays.

use std::{fmt, str::FromStr};

/// Maximum accepted character length for an uploaded SPR filename.
pub const MAX_CHARS: usize = 255;

/// A safe, non-blank `.spr` filename with no path separators or control characters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SprFilename(String);

/// Why a candidate SPR filename was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SprFilenameError {
    #[error("The uploaded filename must be no longer than 255 characters")]
    TooLong,
    #[error("The uploaded filename must not be blank")]
    Blank,
    #[error("The uploaded filename must not contain control characters")]
    ControlCharacter,
    #[error("The uploaded filename must be a safe SPR filename")]
    InvalidShape,
}

impl SprFilenameError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::TooLong => "The uploaded filename must be no longer than 255 characters",
            Self::Blank => "The uploaded filename must not be blank",
            Self::ControlCharacter => "The uploaded filename must not contain control characters",
            Self::InvalidShape => "The uploaded filename must be a safe SPR filename",
        }
    }
}

impl SprFilename {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SprFilename {
    type Error = SprFilenameError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.chars().count() > MAX_CHARS {
            return Err(SprFilenameError::TooLong);
        }
        if value.trim().is_empty() {
            return Err(SprFilenameError::Blank);
        }
        if value.chars().any(char::is_control) {
            return Err(SprFilenameError::ControlCharacter);
        }
        if value.contains(['/', '\\']) || !value.to_ascii_lowercase().ends_with(".spr") {
            return Err(SprFilenameError::InvalidShape);
        }
        Ok(Self(value))
    }
}

impl FromStr for SprFilename {
    type Err = SprFilenameError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

impl AsRef<str> for SprFilename {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for SprFilename {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_safe_spr_filenames() {
        assert!("piranhot.spr".parse::<SprFilename>().is_ok());
        assert!(
            "driver_track_vehicle_time.SPR"
                .parse::<SprFilename>()
                .is_ok()
        );
        assert_eq!(
            "not-a-replay.txt".parse::<SprFilename>(),
            Err(SprFilenameError::InvalidShape)
        );
        assert_eq!(
            "../piranhot.spr".parse::<SprFilename>(),
            Err(SprFilenameError::InvalidShape)
        );
        assert_eq!(
            "folder\\piranhot.spr".parse::<SprFilename>(),
            Err(SprFilenameError::InvalidShape)
        );
        assert_eq!(
            "piranhot\n.spr".parse::<SprFilename>(),
            Err(SprFilenameError::ControlCharacter)
        );
        assert_eq!("   ".parse::<SprFilename>(), Err(SprFilenameError::Blank));
        assert_eq!(
            format!("{}.spr", "a".repeat(252)).parse::<SprFilename>(),
            Err(SprFilenameError::TooLong)
        );
        assert!(
            format!("{}.spr", "a".repeat(251))
                .parse::<SprFilename>()
                .is_ok()
        );
        assert!(
            format!("{}.spr", "é".repeat(251))
                .parse::<SprFilename>()
                .is_ok()
        );
    }
}
