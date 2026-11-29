//! ZINC's configuration: the LFS server it drives, what it races there, the
//! licence ladder, and the message of the day.

use anyhow::{Context, ensure};
use insim::core::{track::Track, vehicle::Vehicle};
use insim_extra::{
    commands::time::{Month, TimeOfDay},
    kitcar::{
        director::{Combo, Cycle, Layout, StartOrder},
        services::motd::Motd,
    },
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::time::Duration;

use crate::{race_length::RaceLength, zinc::Ladder};

/// Everything `lfsplanet zinc run` needs: the optional `zinc` section of the
/// config file. `licences` and `combos` are required; the rest have defaults.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincSettings {
    /// LFS InSim address (`host:port`). Start InSim in LFS with `/insim 29999`.
    #[serde(default = "default_insim_address")]
    pub insim_address: String,
    /// InSim admin password, if the host requires one. The director needs it
    /// to change track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_password: Option<String>,
    /// Seconds after the winner finishes before the next race.
    #[serde(default = "default_restart_after_seconds")]
    pub restart_after_seconds: u64,
    /// Shown to each player as they connect, until they close it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motd: Option<MotdSettings>,
    /// The licence ladder: rung `n` needs `n` points, and rungs stack. The
    /// first rung is what every driver starts with.
    pub licences: Vec<Vec<Vehicle>>,
    /// The rotation, reshuffled each pass.
    pub combos: Vec<ComboSettings>,
}

fn default_insim_address() -> String {
    "127.0.0.1:29999".into()
}

fn default_restart_after_seconds() -> u64 {
    60
}

impl Default for ZincSettings {
    fn default() -> Self {
        Self {
            insim_address: default_insim_address(),
            admin_password: None,
            restart_after_seconds: default_restart_after_seconds(),
            motd: None,
            licences: Vec::new(),
            combos: Vec::new(),
        }
    }
}

impl std::fmt::Debug for ZincSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZincSettings")
            .field("insim_address", &self.insim_address)
            .field(
                "admin_password",
                &self.admin_password.as_ref().map(|_| "<redacted>"),
            )
            .field("restart_after_seconds", &self.restart_after_seconds)
            .field("motd", &self.motd)
            .field("licences", &self.licences)
            .field("combos", &self.combos)
            .finish()
    }
}

impl ZincSettings {
    /// Check everything that can be checked without LFS or the database.
    pub fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            !self.combos.is_empty(),
            "zinc.combos is empty: add at least one combo to race"
        );
        ensure!(
            self.licences.first().is_some_and(|rung| !rung.is_empty()),
            "zinc.licences needs a first rung: the cars every driver starts with"
        );
        for (index, combo) in self.combos.iter().enumerate() {
            combo
                .validate()
                .with_context(|| format!("invalid zinc.combos[{index}] ({})", combo.label()))?;
        }
        Ok(())
    }

    /// Every track the combos race on.
    pub fn tracks(&self) -> impl Iterator<Item = Track> + '_ {
        self.combos.iter().map(|combo| combo.track)
    }

    /// Every vehicle the combos and licences name.
    pub fn vehicles(&self) -> impl Iterator<Item = Vehicle> + '_ {
        self.licences
            .iter()
            .flatten()
            .chain(self.combos.iter().flat_map(|combo| &combo.vehicles))
            .copied()
    }

    pub(crate) fn ladder(&self) -> Ladder {
        Ladder::new(self.licences.clone())
    }

    pub(crate) fn rotation(&self) -> Cycle {
        Cycle::new(self.combos.iter().map(ComboSettings::to_combo)).shuffle()
    }

    pub(crate) fn restart_after(&self) -> Duration {
        Duration::from_secs(self.restart_after_seconds)
    }
}

/// The message of the day.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MotdSettings {
    pub title: String,
    /// One line each; keep them to about 50 characters. LFS colour codes
    /// (`^3`) work.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The close button's label. `CLOSE` if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
}

impl MotdSettings {
    pub(crate) fn to_motd(&self) -> Motd {
        let motd = self
            .lines
            .iter()
            .fold(Motd::new(self.title.as_str()), |motd, line| {
                motd.line(line.as_str())
            });
        match &self.button {
            Some(button) => motd.button(button.as_str()),
            None => motd,
        }
    }
}

/// One entry in the rotation.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ComboSettings {
    /// Shown to players in place of the track code, such as "Blackwood GP".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub track: Track,
    /// A layout saved on the server, loaded with `/axload`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    pub length: RaceLength,
    /// Wind strength: 0 for none.
    #[serde(default)]
    pub wind: u8,
    #[serde(default)]
    pub start: StartSetting,
    /// Whether drivers must make a pit stop.
    #[serde(default)]
    pub must_pit: bool,
    /// The cars this combo allows; empty allows every car, mods included.
    /// Licences narrow it per driver.
    #[serde(default)]
    pub vehicles: Vec<Vehicle>,
    /// Times of day, one picked at random each visit. Empty leaves the
    /// server's clock alone.
    #[serde(default)]
    pub times: Vec<TimeSetting>,
    /// Races before the next combo comes up.
    #[serde(default = "one")]
    pub races: u32,
}

fn one() -> u32 {
    1
}

impl ComboSettings {
    fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.track.to_string())
    }

    fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            self.length.is_representable(),
            "LFS can't run a race of {:?}: use 1 to 99 laps, tens of laps up to 1000, or 1 to 48 hours",
            self.length
        );
        ensure!(self.races > 0, "races must be at least 1");
        for time in &self.times {
            time.validate()?;
        }
        Ok(())
    }

    fn to_combo(&self) -> Combo {
        let mut combo = Combo::untimed(self.track)
            .laps(self.length.into())
            .start(self.start.into())
            .must_pit(self.must_pit)
            .vehicles(self.vehicles.iter().copied())
            .times(self.times.iter().map(|time| time.to_time_of_day()))
            .races(self.races);
        combo.wind = self.wind;
        if let Some(layout) = &self.layout {
            combo = combo.layout(Layout::Axload(layout.clone()));
        }
        if let Some(name) = &self.name {
            combo = combo.name(name.as_str());
        }
        combo
    }
}

/// How the grid is ordered at the start of a race.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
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
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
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
    fn validate(self) -> anyhow::Result<()> {
        if let Self::Set { utc: Some(utc), .. } = self {
            ensure!(
                (-12..=14).contains(&utc),
                "utc offset {utc} is out of range"
            );
        }
        Ok(())
    }

    fn to_time_of_day(self) -> TimeOfDay {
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

const MONTHS: [(&str, Month); 12] = [
    ("Jan", Month::Jan),
    ("Feb", Month::Feb),
    ("Mar", Month::Mar),
    ("Apr", Month::Apr),
    ("May", Month::May),
    ("Jun", Month::Jun),
    ("Jul", Month::Jul),
    ("Aug", Month::Aug),
    ("Sep", Month::Sep),
    ("Oct", Month::Oct),
    ("Nov", Month::Nov),
    ("Dec", Month::Dec),
];

impl std::str::FromStr for DayMonth {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("expected a date as `21 Mar`, got {text:?}");
        let (day, month) = text.trim().split_once(' ').ok_or_else(invalid)?;
        let day: u8 = day.parse().map_err(|_| invalid())?;
        let month = MONTHS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(month.trim()))
            .map(|(_, month)| *month)
            .ok_or_else(invalid)?;
        if !(1..=31).contains(&day) {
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

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
insim_address: lfs:29999
admin_password: hunter2
motd:
  title: ZINC Is Not CTRA
  lines:
    - A tribute to clean community racing.
  button: LET'S RACE
licences:
  - [UF1, XFG]
  - [1DFF72]
  - [XRT, RB4, FXO]
combos:
  - name: Fern Bay Club
    track: FE1
    length: { laps: 3 }
    must_pit: true
    start: reverse
    vehicles: [UF1, XFG, 1DFF72]
    times:
      - set: { at: "00:00" }
      - set: { at: "17:00", date: 21 Mar, speed: 60 }
  - track: AS1
    length: { hours: 1 }
    times: [live]
  - name: Kyoto Mini Oval
    track: KY1X
    layout: Mini Oval
    length: untimed
    races: 2
"#;

    fn example() -> ZincSettings {
        serde_saphyr::from_str(EXAMPLE).unwrap()
    }

    #[test]
    fn a_full_rotation_parses_and_validates() {
        let settings = example();
        settings.validate().unwrap();
        assert_eq!(settings.combos.len(), 3);
        assert_eq!(settings.combos[1].races, 1, "one race by default");
        assert_eq!(
            settings
                .vehicles()
                .filter(|v| *v == Vehicle::Mod(0x1D_FF72))
                .count(),
            2
        );

        let fe1 = settings.combos[0].to_combo();
        assert_eq!(fe1.start, StartOrder::Reverse);
        assert_eq!(
            fe1.time,
            [
                TimeOfDay::fixed(0, 0),
                TimeOfDay::Set {
                    date: Some((21, Month::Mar)),
                    at: Some((17, 0)),
                    utc: None,
                    speed: 60,
                },
            ]
        );
        let ky1x = settings.combos[2].to_combo();
        assert!(matches!(ky1x.layout, Some(Layout::Axload(ref name)) if name == "Mini Oval"));
        assert_eq!(ky1x.races, Some(2));

        let reparsed: ZincSettings =
            serde_saphyr::from_str(&serde_saphyr::to_string(&settings).unwrap()).unwrap();
        assert_eq!(reparsed.combos.len(), 3);
    }

    #[test]
    fn the_admin_password_is_never_printed() {
        let settings = example();
        assert_eq!(settings.admin_password.as_deref(), Some("hunter2"));
        assert!(!format!("{settings:?}").contains("hunter2"));
    }

    #[test]
    fn nothing_to_race_is_rejected() {
        let mut settings = example();
        settings.combos.clear();
        assert!(settings.validate().is_err());

        let mut settings = example();
        settings.licences.clear();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn lengths_lfs_would_round_are_rejected() {
        let mut settings = example();
        settings.combos[0].length = RaceLength::Laps(105);
        let message = format!("{:#}", settings.validate().unwrap_err());
        assert!(
            message.contains("zinc.combos[0] (Fern Bay Club)"),
            "{message}"
        );
    }

    #[test]
    fn bad_times_and_unknown_settings_are_rejected() {
        for yaml in [
            "licences: [[UF1]]\ncombos: []\nport: 1\n",
            "insim_address: lfs:29999\n",
            "licences: [[UF1]]\ncombos:\n  - track: BL1\n    length: untimed\n    lap: 3\n",
            "licences: [[UF1]]\ncombos:\n  - track: BL1\n    length: untimed\n    times: [{ set: { at: \"25:00\" } }]\n",
            "licences: [[UF1]]\ncombos:\n  - track: BL1\n    length: untimed\n    times: [{ set: { date: 21 Smarch } }]\n",
        ] {
            assert!(
                serde_saphyr::from_str::<ZincSettings>(yaml).is_err(),
                "accepted {yaml:?}"
            );
        }
    }
}
