//! Value types shared between ZINC's catalogue YAML and stored combos: grid
//! start order and time-of-day settings.

use anyhow::ensure;
use insim_extra::{
    commands::time::{Month, TimeOfDay},
    kitcar::director::StartOrder,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How the grid is ordered at the start of a race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartSetting {
    /// The order drivers joined in.
    Fixed,
    /// The last race's finishing order.
    #[default]
    Finish,
    /// The last race's finishing order, reversed.
    Reverse,
    /// Shuffled.
    Random,
}

impl StartSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Finish => "finish",
            Self::Reverse => "reverse",
            Self::Random => "random",
        }
    }
}

impl std::str::FromStr for StartSetting {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "fixed" => Ok(Self::Fixed),
            "finish" => Ok(Self::Finish),
            "reverse" => Ok(Self::Reverse),
            "random" => Ok(Self::Random),
            other => Err(format!("unknown start order {other:?}")),
        }
    }
}

impl From<StartSetting> for StartOrder {
    fn from(start: StartSetting) -> Self {
        match start {
            StartSetting::Fixed => Self::Fixed,
            StartSetting::Finish => Self::Finish,
            StartSetting::Reverse => Self::Reverse,
            StartSetting::Random => Self::Random,
        }
    }
}

/// A time of day: `live` for the real time at the track, or
/// `{ set: { at: "17:00", date: "21 Mar", utc: 0, speed: 60 } }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSetting {
    /// The real time at the track.
    Live,
    /// A clock set by hand. Leave out `at` or `date` to keep the server's.
    Set {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<ClockTime>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<DayMonth>,
        /// Whole hours from UTC. The track's own time zone if left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        utc: Option<i8>,
        /// How fast time runs: 0 stops the clock (the default), 1 is real
        /// time, higher is faster.
        #[serde(default)]
        speed: u8,
    },
}

impl TimeSetting {
    pub fn validate(self) -> anyhow::Result<()> {
        if let Self::Set { utc: Some(utc), .. } = self {
            ensure!(
                (-12..=14).contains(&utc),
                "utc offset {utc} is out of range"
            );
        }
        Ok(())
    }

    pub fn to_time_of_day(self) -> TimeOfDay {
        match self {
            Self::Live => TimeOfDay::live(),
            Self::Set {
                at,
                date,
                utc,
                speed,
            } => TimeOfDay::Set {
                date: date.map(|date| (date.day, date.month)),
                at: at.map(|at| (at.hour, at.minute)),
                utc,
                speed,
            },
        }
    }
}

/// A time of day as `HH:MM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockTime {
    pub hour: u8,
    pub minute: u8,
}

impl std::str::FromStr for ClockTime {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("expected a time as HH:MM, got {text:?}");
        let (hour, minute) = text.split_once(':').ok_or_else(invalid)?;
        let hour: u8 = hour.parse().map_err(|_| invalid())?;
        let minute: u8 = minute.parse().map_err(|_| invalid())?;
        if hour > 23 || minute > 59 {
            return Err(invalid());
        }
        Ok(Self { hour, minute })
    }
}

impl std::fmt::Display for ClockTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// A day of the year as `21 Mar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayMonth {
    pub day: u8,
    pub month: Month,
}

const MONTHS: [(&str, Month, u8); 12] = [
    ("Jan", Month::Jan, 31),
    ("Feb", Month::Feb, 29),
    ("Mar", Month::Mar, 31),
    ("Apr", Month::Apr, 30),
    ("May", Month::May, 31),
    ("Jun", Month::Jun, 30),
    ("Jul", Month::Jul, 31),
    ("Aug", Month::Aug, 31),
    ("Sep", Month::Sep, 30),
    ("Oct", Month::Oct, 31),
    ("Nov", Month::Nov, 30),
    ("Dec", Month::Dec, 31),
];

impl std::str::FromStr for DayMonth {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("expected a date as `21 Mar`, got {text:?}");
        let (day, month) = text.trim().split_once(' ').ok_or_else(invalid)?;
        let day: u8 = day.parse().map_err(|_| invalid())?;
        let (month, max_day) = MONTHS
            .iter()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(month.trim()))
            .map(|(_, month, max_day)| (*month, *max_day))
            .ok_or_else(invalid)?;
        if !(1..=max_day).contains(&day) {
            return Err(invalid());
        }
        Ok(Self { day, month })
    }
}

impl std::fmt::Display for DayMonth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.day, self.month)
    }
}

/// Serde through `FromStr` and `Display`.
macro_rules! string_serde {
    ($type:ty) => {
        impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer)?
                    .parse()
                    .map_err(serde::de::Error::custom)
            }
        }
    };
}

string_serde!(ClockTime);
string_serde!(DayMonth);
