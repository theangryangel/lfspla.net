//! ZINC's runtime configuration: the LFS server it drives, the restart grace
//! period, practice duration, and the message of the day.
//!
//! The licence ladder (`zinc_vehicle`) and race rotation (`zinc_combo`) live in
//! PostgreSQL and are seeded from `assets/zinc/` via `lfsplanet seed`.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Everything `lfsplanet zinc run` reads from the `zinc` section of the config
/// file. Every field has a default.
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ZincSettings {
    /// LFS InSim address (`host:port`). Start InSim in LFS with `/insim 29999`.
    pub insim_address: String,
    /// InSim admin password, if the host requires one. The director needs it
    /// to change track.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_password: Option<String>,
    /// Seconds after the winner finishes before the next race.
    pub restart_after_seconds: u64,
    /// Practice before the first race on each combo, in seconds. Zero disables it.
    pub practice_seconds: u64,
    /// Optional LFS join link (e.g. `lfs://join=Server%20Name`) shown as a
    /// "Join server" button on the website.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_url: Option<String>,
    /// Optional base URL where the LFS host publishes saved `.mpr` replays
    /// (e.g. `https://www.lfs.net/static/replays/457954`). When set, ZINC
    /// probes and mirrors saved race replays into attachment storage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_base_url: Option<String>,
    /// Shown to each player as they connect, until they close it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motd: Option<MotdSettings>,
    /// Periodic chat messages. Set to null to disable announcements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announcer: Option<AnnouncerSettings>,
}

impl Default for ZincSettings {
    fn default() -> Self {
        Self {
            insim_address: "127.0.0.1:29999".into(),
            admin_password: None,
            restart_after_seconds: 120,
            practice_seconds: 30,
            join_url: None,
            replay_base_url: None,
            motd: None,
            announcer: Some(AnnouncerSettings::default()),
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
            .field("practice_seconds", &self.practice_seconds)
            .field("join_url", &self.join_url)
            .field("replay_base_url", &self.replay_base_url)
            .field("motd", &self.motd)
            .field("announcer", &self.announcer)
            .finish()
    }
}

impl ZincSettings {
    pub(crate) fn practice_duration(&self) -> Duration {
        Duration::from_secs(self.practice_seconds)
    }

    pub(crate) fn restart_after(&self) -> Duration {
        Duration::from_secs(self.restart_after_seconds)
    }
}

/// Messages rotate in order, with one message per interval while players are connected.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AnnouncerSettings {
    pub interval_seconds: u64,
    pub messages: Vec<String>,
}

impl Default for AnnouncerSettings {
    fn default() -> Self {
        Self {
            interval_seconds: 300,
            messages: vec!["^7Visit ^3lfspla.net ^7- type ^3!cars ^7for this venue's cars and setup requirements.".into()],
        }
    }
}

/// The message of the day.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MotdSettings {
    pub title: String,
    /// Paragraphs are wrapped to fit the welcome dialog and paginated.
    /// LFS colour codes (`^3`) work.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The close button's label. `CLOSE` if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_defaults_to_thirty_seconds_and_can_be_overridden_or_disabled() {
        for (config, seconds) in [
            (serde_json::json!({}), 30),
            (serde_json::json!({"restart_after_seconds": 90}), 30),
            (serde_json::json!({"practice_seconds": 60}), 60),
            (serde_json::json!({"practice_seconds": 0}), 0),
        ] {
            let settings: ZincSettings = serde_json::from_value(config).unwrap();
            assert_eq!(settings.practice_duration(), Duration::from_secs(seconds));
        }
    }
}
