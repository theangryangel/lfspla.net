//! Conversion of player chart results to the shared hotlap response.

use crate::api::v1::PlayerSummary;
use lfsplanet_api_hotlaps::Hotlap;
use lfsplanet_hotlaps::models::player::PlayerChartResult;

pub(in crate::api::v1) fn chart_result_responses(
    results: Vec<PlayerChartResult>,
    player: &PlayerSummary,
) -> Vec<Hotlap> {
    results
        .into_iter()
        .map(|result| Hotlap::from_chart_result(result, player.clone()))
        .collect()
}
