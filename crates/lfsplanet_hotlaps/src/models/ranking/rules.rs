//! Configurable rules for aggregate rankings.

use validator::{Validate, ValidationError};

/// Numeric configuration for the one aggregate ranking system.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Deserialize,
    serde::Serialize,
    utoipa::ToSchema,
    Validate,
)]
#[validate(schema(function = "validate_nation_driver_limit"))]
#[serde(deny_unknown_fields)]
pub struct RankingRules {
    #[validate(range(min = 1))]
    pub benchmark_percent: i32,
    #[validate(range(min = 1))]
    pub nation_max_points: i32,
    #[validate(range(min = 1))]
    pub nation_driver_limit: i32,
}

fn validate_nation_driver_limit(rules: &RankingRules) -> Result<(), ValidationError> {
    if rules.nation_driver_limit > rules.nation_max_points {
        return Err(ValidationError::new(
            "nation_driver_limit_exceeds_max_points",
        ));
    }
    Ok(())
}
