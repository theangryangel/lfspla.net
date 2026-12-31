//! Conversion of player chart results to the shared hotlap response.

use crate::web::PlayerSummary;
use crate::web::v1::hotlaps::response::Hotlap;
use lfsplanet_hotlaps::models::player::PlayerChartResult;

pub(in crate::web::v1) fn chart_result_responses(
    results: Vec<PlayerChartResult>,
    player: &PlayerSummary,
) -> Vec<Hotlap> {
    results
        .into_iter()
        .map(|result| Hotlap::from_chart_result(result, player.clone()))
        .collect()
}
