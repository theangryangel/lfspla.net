//! Timeout policy for replay validation.

use serde::{Deserialize, Serialize};

use lfsplanet_core::settings::Seconds;

/// How the HLVC validator bounds execution.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ValidationSettings {
    /// Hard deadline for a single LFS HLVC invocation.
    #[serde(rename = "timeout_seconds")]
    pub timeout: Seconds<300>,
}
