#![doc = include_str!("../README.md")]

mod job;
mod runner;
#[cfg(test)]
mod tests;

pub use job::{
    DEFAULT_MAX_ATTEMPTS, EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, enqueue,
    enqueue_with_options,
};
pub use runner::{Processor, RecordProcessor, Runner, Step};
