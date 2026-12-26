//! Runs the application's background job processors.

use crate::{cli::Args, settings::Settings};
use lfsplanet_core::{db, storage};
use lfsplanet_hotlaps::services::validate_hotlap::HotlapValidation;
use lfsplanet_jobs::Runner;
use std::time::Duration;
pub(crate) async fn run(args: &Args) -> anyhow::Result<()> {
    let settings = Settings::load(&args.config)?;
    let database = db::connect(&settings.database, 4).await?;
    let object_store = storage::build(&settings.storage)?;
    let poll_interval = settings.hotlaps.validation.poll_interval.duration();
    // Keep the job lease longer than the HLVC execution deadline so a slow validation is not reclaimed mid-run.
    let lease_timeout = settings
        .hotlaps
        .validation
        .timeout
        .duration()
        .saturating_add(Duration::from_secs(60));
    let processor = HotlapValidation {
        database: database.clone(),
        object_store,
        runtime: settings.hotlaps.runtime,
        installation_root: settings.hotlaps.installation_root.path().to_owned(),
        settings: settings.hotlaps.validation,
    };
    tracing::info!("background worker started");
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let mut signal_result = Ok(());
    Runner::new(database)
        .poll_interval(poll_interval)?
        .lease_timeout(lease_timeout)?
        .register(processor, 1)?
        .run(async {
            #[cfg(unix)]
            tokio::select! {
                result = tokio::signal::ctrl_c() => signal_result = result,
                _ = terminate.recv() => {}
            }
            #[cfg(not(unix))]
            {
                signal_result = tokio::signal::ctrl_c().await;
            }
        })
        .await?;
    signal_result?;
    tracing::info!("background worker stopped");
    Ok(())
}
