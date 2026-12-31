//! Badge definitions attached to stored rankings.

use lfsplanet_core::badge_slug::BadgeSlug;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

/// Presentation and eligibility rules for a badge owned by one era ranking.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RankingBadgeDefinition {
    /// Catalogue badge slug.
    pub id: BadgeSlug,
    /// Which personal-ranking entries receive the badge.
    pub qualification: RankingBadgeQualification,
    /// An additional award for completing every chart, regardless of position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion: Option<RankingCompletionBadgeDefinition>,
}

/// Optional completion award alongside the ranking's primary badge.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RankingCompletionBadgeDefinition {
    pub id: BadgeSlug,
}

impl RankingBadgeDefinition {
    pub fn result_limit(&self) -> u64 {
        if self.completion.is_some() {
            u64::MAX
        } else {
            self.qualification.result_limit()
        }
    }
}

/// Eligibility strategies supported by ranking-derived badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RankingBadgeQualification {
    /// Leading players present in the personal ranking, optionally bounded.
    Ranked {
        /// Maximum number of leading entries awarded the badge, if bounded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<NonZeroU64>,
    },
    /// Only players with a result on every chart selected by the ranking.
    Complete,
}

impl RankingBadgeQualification {
    /// Maximum number of personal-ranking rows needed to award this badge.
    pub const fn result_limit(self) -> u64 {
        match self {
            Self::Ranked { limit: Some(limit) } => limit.get(),
            Self::Ranked { limit: None } | Self::Complete => u64::MAX,
        }
    }
}
