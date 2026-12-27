#[cfg(test)]
mod tests;

use crate::models::ranking::RankingBadgeQualification;

pub fn qualifies_for_ranking_badge(
    qualification: RankingBadgeQualification,
    completed_charts: i64,
    total_charts: usize,
    entry_index: usize,
) -> bool {
    match qualification {
        RankingBadgeQualification::Ranked { .. } => {
            (entry_index as u64) < qualification.result_limit()
        }
        RankingBadgeQualification::Complete => {
            usize::try_from(completed_charts).is_ok_and(|completed| completed == total_charts)
        }
    }
}
