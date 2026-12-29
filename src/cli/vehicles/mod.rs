//! Vehicle commands, including Vehicle Mod synchronisation from the LFS API.

mod sync_mods;

use crate::cli::Args;
use anyhow::Context;
use clap::Subcommand;

/// Vehicle operation.
#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
pub(crate) enum VehiclesCommand {
    /// Synchronize Vehicle Mods metadata and covers from the LFS API.
    SyncMods,
}

/// Runs one vehicle command.
pub(crate) async fn run(args: &Args, action: &VehiclesCommand) -> anyhow::Result<()> {
    let VehiclesCommand::SyncMods = action;
    let (settings, database) = super::connect(args).await?;
    let client = settings.lfs_net.client()?.context(
        "LFS OAuth credentials are required for Vehicle Mod synchronization; configure lfs_net.oauth",
    )?;
    sync_mods::sync_mods(client, &settings.storage, &database).await
}
