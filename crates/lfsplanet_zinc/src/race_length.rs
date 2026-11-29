//! How long a race runs, in every form LFS supports.

use insim::insim::RaceLaps;
use serde::{Deserialize, Serialize};

/// A race's length. Mirrors [`RaceLaps`], with a friendlier YAML form:
/// `untimed`, `practice`, `{ laps: 3 }` or `{ hours: 1 }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceLength {
    /// No lap count: the race runs until it's ended.
    Untimed,
    /// A practice session.
    Practice,
    /// A fixed number of laps.
    Laps(u16),
    /// A time-based race.
    Hours(u8),
}

impl RaceLength {
    /// Whether LFS can run exactly this length: 1 to 99 laps, then tens up to
    /// 1000, or 1 to 48 hours. Anything else LFS would round.
    pub fn is_representable(self) -> bool {
        match self {
            Self::Untimed | Self::Practice => true,
            Self::Laps(laps) => {
                (1..=99).contains(&laps) || ((100..=1000).contains(&laps) && laps % 10 == 0)
            }
            Self::Hours(hours) => (1..=48).contains(&hours),
        }
    }
}

impl RaceLength {
    /// The two columns it's stored in: a kind, and a count for laps or hours.
    pub fn to_columns(self) -> (&'static str, Option<i32>) {
        match self {
            Self::Untimed => ("untimed", None),
            Self::Practice => ("practice", None),
            Self::Laps(laps) => ("laps", Some(laps.into())),
            Self::Hours(hours) => ("hours", Some(hours.into())),
        }
    }

    /// Read back from [`to_columns`](Self::to_columns). `None` for anything
    /// it wouldn't have written.
    pub fn from_columns(kind: &str, count: Option<i32>) -> Option<Self> {
        match (kind, count) {
            ("untimed", None) => Some(Self::Untimed),
            ("practice", None) => Some(Self::Practice),
            ("laps", Some(laps)) => u16::try_from(laps).ok().map(Self::Laps),
            ("hours", Some(hours)) => u8::try_from(hours).ok().map(Self::Hours),
            _ => None,
        }
    }
}

impl From<RaceLength> for RaceLaps {
    fn from(length: RaceLength) -> Self {
        match length {
            RaceLength::Untimed => Self::Untimed,
            RaceLength::Practice => Self::Practice,
            RaceLength::Laps(laps) => Self::Laps(laps.into()),
            RaceLength::Hours(hours) => Self::Hours(hours.into()),
        }
    }
}

impl TryFrom<RaceLaps> for RaceLength {
    type Error = RaceLaps;

    /// Fails only for lengths beyond what LFS can send, or a form insim adds
    /// later.
    fn try_from(laps: RaceLaps) -> Result<Self, RaceLaps> {
        match laps {
            RaceLaps::Untimed => Ok(Self::Untimed),
            RaceLaps::Practice => Ok(Self::Practice),
            RaceLaps::Laps(n) => u16::try_from(n).map(Self::Laps).map_err(|_| laps),
            RaceLaps::Hours(n) => u8::try_from(n).map(Self::Hours).map_err(|_| laps),
            _ => Err(laps),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_naturally_in_yaml() {
        for (yaml, length) in [
            ("untimed", RaceLength::Untimed),
            ("practice", RaceLength::Practice),
            ("laps: 3", RaceLength::Laps(3)),
            ("hours: 1", RaceLength::Hours(1)),
        ] {
            assert_eq!(
                serde_saphyr::from_str::<RaceLength>(yaml).unwrap(),
                length,
                "{yaml}"
            );
        }
    }

    #[test]
    fn round_trips_through_every_length_lfs_can_send() {
        for byte in 0..=u8::MAX {
            let laps = RaceLaps::from(byte);
            let length = RaceLength::try_from(laps).unwrap();
            assert!(length.is_representable(), "{byte}: {length:?}");
            assert_eq!(u8::from(RaceLaps::from(length)), u8::from(laps), "{byte}");
        }
    }

    #[test]
    fn stored_columns_round_trip_and_reject_nonsense() {
        for length in [
            RaceLength::Untimed,
            RaceLength::Practice,
            RaceLength::Laps(3),
            RaceLength::Hours(24),
        ] {
            let (kind, count) = length.to_columns();
            assert_eq!(RaceLength::from_columns(kind, count), Some(length));
        }
        for (kind, count) in [
            ("laps", None),
            ("untimed", Some(3)),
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
