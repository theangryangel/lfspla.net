//! ZINC Is Not CTRA: a small tribute to the community-run LFS network whose
//! points and licence system made clean public racing work. Not affiliated.
//!
//! - Races rotate through the seeded combos (`zinc_combo`), reshuffled each
//!   pass, restarting shortly after the winner.
//! - A confirmed, clean result (`Res` without a disqualification) earns a point.
//! - Yellow flags and collisions are counted, but only while you're racing.
//! - Temporary lower-left prompts show countdowns, round votes and pit requirements.
//! - A message of the day greets everyone as they connect, until they close it.
//! - `!top` opens the leaderboard; `!rank` shows standing, points, SR and next unlocks.
//! - `!cars` shows the active venue's variants, setups, and licence requirements.
//! - A separate announcer periodically points players to the website and commands.
//! - Each point unlocks more cars on the licence ladder (`zinc_vehicle`).
//!   Drivers keep every car they unlock.
//! - A persistent active event can replace normal Zinc with another service.
//!   The initial Idle format provides a quiet spectator lobby.

pub mod combo_config;
pub mod models;
pub mod narrative;
pub mod race_length;
pub mod safety;
pub mod services;
pub mod settings;
pub mod tyres;

pub use services::server::run;
pub use settings::ZincSettings;
