//! Configurable rules for aggregate rankings.

use anyhow::ensure;

/// Numeric configuration for the one aggregate ranking system.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize, utoipa::ToSchema,
)]
#[serde(deny_unknown_fields)]
pub struct RankingRules {
    pub benchmark_percent: i32,
    pub nation_max_points: i32,
    pub nation_driver_limit: i32,
}

impl RankingRules {
    pub fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            self.benchmark_percent >= 1,
            "benchmark_percent must be at least 1"
        );
        ensure!(
            self.nation_max_points >= 1,
            "nation_max_points must be at least 1"
        );
        ensure!(
            self.nation_driver_limit >= 1,
            "nation_driver_limit must be at least 1"
        );
        ensure!(
            self.nation_driver_limit <= self.nation_max_points,
            "nation_driver_limit must not exceed nation_max_points"
        );
        Ok(())
    }
}
