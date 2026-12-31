//! Runs the application's background job processors.

use std::time::Duration;

use crate::{Planet, cli::Args};
use lfsplanet_hotlaps::services::{
    rebuild_badges::EraBadgeRebuilding, validate_hotlap::HotlapValidation,
};
use lfsplanet_jobs::Runner;
use lfsplanet_zinc::ZincReplayMirroring;

pub(crate) async fn run(args: &Args) -> anyhow::Result<()> {
    let planet = Planet::connect(&args.config, 4).await?;
    let object_store = planet.object_store()?;
    let poll_interval = planet.settings.worker.poll_interval.duration();
    // Keep the job lease longer than the HLVC execution deadline so a slow validation is not reclaimed mid-run.
    let lease_timeout = planet
        .settings
        .hotlaps
        .validation
        .timeout
        .duration()
        .saturating_add(Duration::from_secs(60));
    let mut runner = Runner::new(planet.database.clone())
        .poll_interval(poll_interval)?
        .lease_timeout(lease_timeout)?
        .register(
            HotlapValidation {
                database: planet.database.clone(),
                object_store: object_store.clone(),
                runtime: planet.settings.hotlaps.runtime,
                installation_root: planet.settings.hotlaps.installation_root.path().to_owned(),
                settings: planet.settings.hotlaps.validation,
            },
            1,
        )?
        .register(
            EraBadgeRebuilding {
                database: planet.database.clone(),
            },
            1,
        )?;
    if let Some(base_url) = planet
        .settings
        .zinc
        .as_ref()
        .and_then(|zinc| zinc.replay_base_url.as_deref())
    {
        let replays = ZincReplayMirroring::new(planet.database, object_store, base_url)?;
        runner = runner.register(replays, 2)?;
    }
    tracing::info!("background worker started");
    runner.run(crate::shutdown_signal()?).await?;
    tracing::info!("background worker stopped");
    Ok(())
}
