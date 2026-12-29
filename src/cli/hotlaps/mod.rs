//! Operator commands owned by the hotlaps crate: stored hotlaps and LFS
//! installations.

use clap::Subcommand;

/// Hotlaps operation.
#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
pub(crate) enum HotlapsCommand {
    /// Delete a stored hotlap and restore affected personal bests and rankings.
    Delete {
        #[arg(value_name = "HOTLAP_ID", value_parser = clap::value_parser!(i64).range(1..))]
        id: i64,
    },
    /// Add and maintain named LFS installations.
    Installation {
        #[command(subcommand)]
        action: installation::InstallationCommand,
    },
}

mod delete;
mod installation;

use crate::cli::Args;

/// Runs one hotlaps command.
pub(crate) async fn run(args: &Args, action: &HotlapsCommand) -> anyhow::Result<()> {
    match action {
        HotlapsCommand::Delete { id } => delete::run(args, *id).await,
        HotlapsCommand::Installation { action } => installation::run(args, action).await,
    }
}
