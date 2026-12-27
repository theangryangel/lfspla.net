//! Settings for the background job worker process.

use serde::{Deserialize, Serialize};

use super::types::Seconds;

/// How `lfsplanet worker` polls the job queue.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorkerSettings {
    /// Delay between checks when a job queue is empty.
    #[serde(rename = "poll_interval_seconds")]
    pub poll_interval: Seconds<2>,
}
