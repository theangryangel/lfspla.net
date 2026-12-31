//! lfspla.net API, replay validator, ZINC, and CLI shared library.

mod catalogue;
mod cli;
pub mod settings;
pub mod web;
mod worker;

use std::{future::Future, path::Path, sync::Arc};

use clap::Parser;
use object_store::ObjectStore;
use sea_orm::DatabaseConnection;
use tracing_subscriber::EnvFilter;

use crate::settings::Settings;

const DEFAULT_LOG_FILTER: &str = "warn,lfsplanet=info,lfsplanet_zinc=info";

/// Loaded application settings and database pool shared by every process.
#[derive(Clone)]
pub struct Planet {
    pub settings: Settings,
    pub database: DatabaseConnection,
}

impl Planet {
    /// Loads YAML settings and opens a PostgreSQL connection pool.
    pub async fn connect(
        config_path: impl AsRef<Path>,
        max_connections: u32,
    ) -> anyhow::Result<Self> {
        let settings = Settings::load(config_path)?;
        let database = lfsplanet_core::db::connect(&settings.database, max_connections).await?;
        Ok(Self { settings, database })
    }

    /// Builds the configured object store backend.
    pub fn object_store(&self) -> anyhow::Result<Arc<dyn ObjectStore>> {
        lfsplanet_core::storage::build(&self.settings.storage)
    }

    /// Wires the public HTTP router, middleware, and runtime dependencies.
    pub fn web_router(&self) -> anyhow::Result<axum::Router> {
        web::application(&self.database, &self.settings)
    }
}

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

/// Installs graceful shutdown listeners (`Ctrl+C` and Unix `SIGTERM`) and
/// returns a future that resolves when either signal arrives.
pub(crate) fn shutdown_signal() -> anyhow::Result<impl Future<Output = ()>> {
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    Ok(async move {
        #[cfg(unix)]
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                if let Err(error) = result {
                    tracing::error!(?error, "failed to listen for Ctrl+C");
                }
            }
            _ = terminate.recv() => {}
        }
        #[cfg(not(unix))]
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(?error, "failed to listen for Ctrl+C");
        }
    })
}
