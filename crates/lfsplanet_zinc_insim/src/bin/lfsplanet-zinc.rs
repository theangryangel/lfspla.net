//! Standalone ZINC InSim server binary.

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::Parser;
use lfsplanet_core::{db, settings::DatabaseSettings};
use lfsplanet_zinc::ZincSettings;
use serde::Deserialize;
use tracing_subscriber::EnvFilter;

const DEFAULT_LOG_FILTER: &str =
    "warn,lfsplanet_zinc=info,lfsplanet_zinc_insim=info,insim_extra=info";

/// Minimal subset of `planet.yaml` needed by the standalone ZINC InSim server.
///
/// Unknown sections (`web`, `worker`, `hotlaps`, `storage`, `lfs_net`) are
/// intentionally ignored so both binaries can share one configuration file.
#[derive(Deserialize)]
struct Config {
    database: DatabaseSettings,
    #[serde(default)]
    zinc: Option<ZincSettings>,
}

impl Config {
    fn load(path: &Path) -> anyhow::Result<Self> {
        let path = std::path::absolute(path)
            .with_context(|| format!("failed to resolve {}", path.display()))?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read config file {}", path.display()))?;
        serde_saphyr::from_str(&text)
            .with_context(|| format!("failed to parse config file {}", path.display()))
    }
}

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

fn init_logging() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_LOG_FILTER.into()),
        )
        .init();
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging();
    let args = Args::parse();
    let config = Config::load(&args.config)?;
    let zinc = config
        .zinc
        .as_ref()
        .with_context(|| format!("{} has no zinc section", args.config.display()))?;
    let database = db::connect(&config.database, 4).await?;
    lfsplanet_zinc_insim::run(zinc, &database).await
}
