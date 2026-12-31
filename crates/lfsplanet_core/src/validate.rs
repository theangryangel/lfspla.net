//! Shared input checks.

use anyhow::ensure;
use validator::ValidationError;

/// Requires 1 to `max` characters that are not all whitespace.
pub fn bounded_text(value: &str, name: &str, max: usize) -> anyhow::Result<()> {
    ensure!(
        !value.trim().is_empty() && value.chars().count() <= max,
        "{name} must contain 1 to {max} characters"
    );
    Ok(())
}

pub fn validate_non_blank(value: &str) -> Result<(), ValidationError> {
    if value.trim().is_empty() {
        return Err(ValidationError::new("blank"));
    }
    Ok(())
}
