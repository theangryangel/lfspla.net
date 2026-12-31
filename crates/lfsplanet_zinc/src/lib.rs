//! ZINC Is Not CTRA: a small tribute to the community-run LFS network whose
//! points and licence system made clean public racing work. Not affiliated.
//!
//! - Races rotate through the seeded combos (`zinc_combo`), drawing weighted
//!   from the least recently played half, restarting shortly after the winner.
//! - A confirmed, clean result (`Res` without a disqualification) earns a point.
//! - Yellow flags and collisions are counted, but only while you're racing.
//! - Temporary lower-left prompts show countdowns, round votes and pit requirements.
//! - A message of the day greets everyone as they connect, until they close it.
//! - `!top` opens the leaderboard; `!rank` shows standing, points, SR and next unlocks.
//! - `!cars` shows the active venue's variants, setups, and licence requirements.
//! - A separate announcer periodically points players to the website and commands.
//! - Each point unlocks more cars on the licence ladder (`zinc_vehicle`).
//!   Drivers keep every car they unlock.

pub mod combo_config;
#[cfg(feature = "demo")]
pub mod demo;
pub mod models;
pub mod narrative;
pub mod race_length;
pub mod safety;
pub mod services;
pub mod settings;
pub mod tyres;

pub use services::replays::{MirrorZincReplay, ZincReplayMirroring};
pub use settings::ZincSettings;
