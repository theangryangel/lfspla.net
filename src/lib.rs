//! lfspla.net API, replay validator, ZINC, and CLI shared library.

pub mod api;
mod catalogue;
mod cli;
mod community_card;
pub(crate) use lfsplanet_api_core::personal_access_token;
pub mod settings;

use clap::Parser;
use tracing_subscriber::EnvFilter;

const DEFAULT_LOG_FILTER: &str = "warn,lfsplanet=info,lfsplanet_zinc=info,insim_extra=info";

/// Initializes stderr tracing with `RUST_LOG` or the default filter.
pub fn init_logging() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_LOG_FILTER.into()),
        )
        .init();
}

/// Parses CLI arguments and dispatches the main `lfsplanet` command.
pub async fn run_cli() -> anyhow::Result<()> {
    let args = cli::Args::parse();
    cli::run(&args).await
}
