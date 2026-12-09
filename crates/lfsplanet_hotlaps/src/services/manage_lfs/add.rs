//! Add a named LFS installation from a downloaded installer.

use crate::installation_id::InstallationId;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, bail, ensure};
use futures::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::installation_path;
use crate::settings::HotlapSettings;

/// Inputs for preparing and unlocking a new installation.
pub struct AddInstallation<'a> {
    pub installation_id: &'a InstallationId,
    pub download_url: &'a str,
    pub username: &'a str,
    pub unlock_code: &'a str,
    pub command_timeout: Duration,
    /// Deadline for one installer download request.
    pub download_timeout: Duration,
}

pub async fn add(settings: &HotlapSettings, input: AddInstallation<'_>) -> anyhow::Result<PathBuf> {
    ensure!(
        !input.command_timeout.is_zero(),
        "command timeout must be greater than zero"
    );

    lfsplanet_lfs_installations::ensure_supported()?;
    let installation_dir =
        new_installation_path(settings.installation_root.path(), input.installation_id)?;

    let cache_root = settings.installer_cache_root();
    let setup =
        cached_installer_path(&cache_root, input.download_url, input.download_timeout).await?;
    lfsplanet_lfs_installations::install(
        &settings.runtime,
        &setup,
        &installation_dir,
        input.username,
        input.unlock_code,
        input.command_timeout,
    )
    .await?;

    Ok(installation_dir)
}

fn new_installation_path(
    root: &Path,
    installation_id: &InstallationId,
) -> anyhow::Result<std::path::PathBuf> {
    let installation_dir = installation_path(root, installation_id)?;
    match fs::symlink_metadata(&installation_dir) {
        Ok(_) => bail!(
            "LFS installation {installation_id:?} already exists at {}",
            installation_dir.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error)
                .with_context(|| format!("failed to inspect {}", installation_dir.display()));
        }
    }
    Ok(installation_dir)
}

async fn cached_installer_path(
    root: &Path,
    url: &str,
    inactivity_timeout: Duration,
) -> anyhow::Result<PathBuf> {
    tokio::fs::create_dir_all(root)
        .await
        .with_context(|| format!("failed to create installer cache {}", root.display()))?;
    let destination = installer_cache_path(root, url);
    match tokio::fs::metadata(&destination).await {
        Ok(metadata) if metadata.is_file() && metadata.len() > 0 => {
            tracing::info!(path = %destination.display(), "using cached LFS installer");
            return Ok(destination);
        }
        Ok(_) => {
            tokio::fs::remove_file(&destination)
                .await
                .with_context(|| {
                    format!(
                        "failed to remove invalid cache entry {}",
                        destination.display()
                    )
                })?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error)
                .with_context(|| format!("failed to inspect {}", destination.display()));
        }
    }

    let temporary = destination.with_extension("part");
    tracing::info!(url, "downloading LFS installer");
    let client = lfsplanet_lfs_net_api::download_client(inactivity_timeout)
        .context("failed to build installer download client")?;
    let response = client
        .get(url)
        .send()
        .await
        .context("failed to download LFS installer")?
        .error_for_status()
        .context("LFS installer server returned an error")?;

    let mut file = tokio::fs::File::create(&temporary)
        .await
        .with_context(|| format!("failed to create {}", temporary.display()))?;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = tokio::time::timeout(inactivity_timeout, stream.next())
        .await
        .context("installer download stalled")?
    {
        let chunk = chunk.context("failed while streaming LFS installer")?;
        file.write_all(&chunk)
            .await
            .with_context(|| format!("failed to write {}", temporary.display()))?;
    }
    file.sync_all()
        .await
        .with_context(|| format!("failed to sync {}", temporary.display()))?;
    drop(file);
    tokio::fs::rename(&temporary, &destination)
        .await
        .with_context(|| format!("failed to cache LFS installer at {}", destination.display()))?;

    Ok(destination)
}

fn installer_cache_path(root: &Path, url: &str) -> PathBuf {
    root.join(format!(
        "{}.exe",
        hex::encode(Sha256::digest(url.as_bytes()))
    ))
}
