//! Runs the application's background record processors.

use crate::{cli::Args, settings::Settings};
use lfsplanet_core::{db, storage};
use lfsplanet_hotlaps::services::validate_hotlap::HotlapValidation;
use lfsplanet_jobs::Runner;
pub(crate) async fn run(args: &Args) -> anyhow::Result<()> {
    let settings = Settings::load(&args.config)?;
    let database = db::connect(&settings.database, 4).await?;
    let object_store = storage::build(&settings.storage)?;
    let poll_interval = settings.hotlaps.validation.poll_interval.duration();
    let notifications = lfsplanet_hotlaps::services::deliver_webhook::WebhookNotifications::new(
        database.clone(),
        settings.web.public_base_url.url().clone(),
    )?;
    let webhook_workers = settings.hotlaps.webhooks.workers.get();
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
        .register_record(processor, 1)?
        .register_record(notifications, webhook_workers)?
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
