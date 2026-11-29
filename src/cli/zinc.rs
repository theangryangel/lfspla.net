//! Operator commands owned by the ZINC crate.

use crate::{cli::Args, settings::Settings};
use anyhow::Context;
use clap::Subcommand;
use lfsplanet_core::db;

/// ZINC operation.
#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
pub(crate) enum ZincCommand {
    /// Connect to the LFS server in `zinc.insim_address` and run until it closes.
    Run,
}

/// Runs one ZINC command.
pub(crate) async fn run(args: &Args, action: &ZincCommand) -> anyhow::Result<()> {
    match action {
        ZincCommand::Run => {
            let settings = Settings::load(&args.config)?;
            let zinc = settings
                .zinc
                .as_ref()
                .with_context(|| format!("{} has no zinc section", args.config.display()))?;
            let database = db::connect(&settings.database, 2).await?;
            lfsplanet_zinc::run(zinc, &database).await
        }
    }
}
