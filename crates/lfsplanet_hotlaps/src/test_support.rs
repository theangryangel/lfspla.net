//! Shared test data for hotlaps and the binary that composes it.

/// A player, era, chart, ranking, replay attachment and pending upload.
pub const FIXTURE_SQL: &str = include_str!("../fixtures/hotlaps.sql");

pub use lfsplanet_core::test_support::{assets_dir, bundled_files, count, sweep};
