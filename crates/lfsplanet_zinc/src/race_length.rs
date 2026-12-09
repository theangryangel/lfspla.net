//! How long a ZINC race runs: a lap count or an hour count.

use insim::insim::RaceLaps;
use serde::{Deserialize, Serialize};

/// A race's length in YAML: `{ laps: 3 }` or `{ hours: 1 }`.
///
/// Untimed and practice sessions are not allowed because ZINC only tracks and
/// rotates timed/lap races.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceLength {
    Laps(u16),
    Hours(u8),
}

impl RaceLength {
    /// Whether LFS can run exactly this length: 1 to 99 laps, then tens up to
    /// 1000, or 1 to 48 hours. Anything else LFS would round.
    pub fn is_representable(self) -> bool {
        match self {
            Self::Laps(laps) => {
                (1..=99).contains(&laps) || ((100..=1000).contains(&laps) && laps % 10 == 0)
            }
            Self::Hours(hours) => (1..=48).contains(&hours),
        }
    }

    /// The two columns it's stored in: a kind and its count.
    pub fn to_columns(self) -> (&'static str, i32) {
        match self {
            Self::Laps(laps) => ("laps", laps.into()),
            Self::Hours(hours) => ("hours", hours.into()),
        }
    }

    /// Read back from [`to_columns`](Self::to_columns). `None` for anything
    /// it wouldn't have written.
    pub fn from_columns(kind: &str, count: Option<i32>) -> Option<Self> {
        match (kind, count) {
            ("laps", Some(laps)) => u16::try_from(laps).ok().map(Self::Laps),
            ("hours", Some(hours)) => u8::try_from(hours).ok().map(Self::Hours),
            _ => None,
        }
    }
}

impl From<RaceLength> for RaceLaps {
    fn from(length: RaceLength) -> Self {
        match length {
            RaceLength::Laps(laps) => Self::Laps(laps.into()),
            RaceLength::Hours(hours) => Self::Hours(hours.into()),
        }
    }
}

impl TryFrom<RaceLaps> for RaceLength {
    type Error = RaceLaps;

    /// Rejects untimed/practice sessions and any length LFS can't represent.
    fn try_from(laps: RaceLaps) -> Result<Self, RaceLaps> {
        let length = match laps {
            RaceLaps::Laps(n) => u16::try_from(n).map(Self::Laps).map_err(|_| laps)?,
            RaceLaps::Hours(n) => u8::try_from(n).map(Self::Hours).map_err(|_| laps)?,
            _ => return Err(laps),
        };
        length.is_representable().then_some(length).ok_or(laps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_every_timed_or_lap_length_lfs_can_send() {
        for byte in 0..=u8::MAX {
            let laps = RaceLaps::from(byte);
            match laps {
                RaceLaps::Untimed | RaceLaps::Practice => {
                    assert!(RaceLength::try_from(laps).is_err(), "{byte}: {laps:?}");
                }
                _ => {
                    let length = RaceLength::try_from(laps).unwrap();
                    assert!(length.is_representable(), "{byte}: {length:?}");
                    assert_eq!(u8::from(RaceLaps::from(length)), u8::from(laps), "{byte}");
                }
            }
        }
    }

    #[test]
    fn stored_columns_round_trip_and_reject_nonsense() {
        for length in [RaceLength::Laps(3), RaceLength::Hours(24)] {
            let (kind, count) = length.to_columns();
            assert_eq!(RaceLength::from_columns(kind, Some(count)), Some(length));
        }
        for (kind, count) in [
            ("untimed", None),
            ("practice", None),
            ("laps", None),
            ("laps", Some(-1)),
            ("sprint", Some(3)),
        ] {
            assert_eq!(
                RaceLength::from_columns(kind, count),
                None,
                "{kind} {count:?}"
            );
        }
    }

    #[test]
    fn lengths_lfs_would_round_are_not_representable() {
        for length in [
            RaceLength::Laps(0),
            RaceLength::Laps(105),
            RaceLength::Laps(1010),
            RaceLength::Hours(0),
            RaceLength::Hours(49),
        ] {
            assert!(!length.is_representable(), "{length:?}");
        }
    }
}
