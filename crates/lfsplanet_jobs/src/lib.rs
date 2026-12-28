#![doc = include_str!("../README.md")]

mod job;
mod runner;
#[cfg(test)]
mod tests;

pub use job::{
    DEFAULT_MAX_ATTEMPTS, EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, QueueKindStats,
    count_finished, enqueue, enqueue_with_options, prune_finished, queue_stats,
};
pub use runner::{Processor, Runner};
