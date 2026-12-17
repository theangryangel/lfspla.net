//! Standalone ZINC InSim server binary.

use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use lfsplanet::settings::Settings;
use lfsplanet_core::{db, storage};

/// ZINC Is Not CTRA: InSim server runner.
#[derive(Debug, Parser)]
#[command(about = "ZINC InSim server")]
struct Args {
    /// Path to the YAML configuration file.
    #[arg(
        short = 'c',
        long = "config",
        value_name = "PATH",
        default_value = "planet.yaml"
    )]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    lfsplanet::init_logging();
    let args = Args::parse();
    let settings = Settings::load(&args.config)?;
    let zinc = settings
        .zinc
        .as_ref()
        .with_context(|| format!("{} has no zinc section", args.config.display()))?;
    let database = db::connect(&settings.database, 4).await?;
    let object_store = storage::build(&settings.storage)?;
    lfsplanet_zinc::run(zinc, &database, object_store).await
}
