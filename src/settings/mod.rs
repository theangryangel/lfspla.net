//! Application configuration composition and YAML loading.

mod types;
mod web;

#[cfg(test)]
use lfsplanet_core::settings::StorageLocation;
pub use lfsplanet_core::settings::{DatabaseSettings, StorageSettings};
pub use lfsplanet_hotlaps::settings::HotlapSettings;
pub use lfsplanet_zinc::ZincSettings;
pub(crate) use types::PublicBaseUrl;
pub use web::WebSettings;

use std::path::Path;

use anyhow::Context;
use serde::{Deserialize, Serialize};

/// Fully resolved settings used by backend processes.
///
/// `web` and `database` remain required in configuration files. Their Rust
/// defaults exist so the CLI can generate a complete development config;
/// every other section may be omitted entirely when loading YAML.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// How every process reaches PostgreSQL.
    pub database: DatabaseSettings,
    /// How the API process presents itself over HTTP.
    pub web: WebSettings,
    /// How the application reaches lfs.net: API credentials and request limits.
    #[serde(default)]
    pub lfs_net: lfsplanet_lfs_net_api::Config,
    /// Upload policy, LFS installations, validation and webhook delivery.
    #[serde(default)]
    pub hotlaps: HotlapSettings,
    /// Where replay files and cached catalogue images are kept.
    #[serde(default)]
    pub storage: StorageSettings,
    /// What `lfsplanet zinc run` races, and where. Only that command needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zinc: Option<ZincSettings>,
}

impl Settings {
    /// Loads and validates settings from a YAML configuration file.
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = std::path::absolute(path.as_ref())
            .with_context(|| format!("failed to resolve {}", path.as_ref().display()))?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read config file {}", path.display()))?;
        let base_dir = path
            .parent()
            .with_context(|| format!("config path {} has no parent", path.display()))?;
        Self::from_yaml(&text, base_dir)
            .with_context(|| format!("failed to load config file {}", path.display()))
    }

    fn from_yaml(text: &str, base_dir: &Path) -> anyhow::Result<Self> {
        let mut settings: Self = serde_saphyr::from_str(text).context("failed to parse YAML")?;
        settings.hotlaps.validate()?;
        // Resolve paths here because deserialization has no config directory.
        settings.hotlaps.resolve_paths(base_dir)?;
        settings.storage.resolve_paths(base_dir);
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a document from the two required sections, plus optional extra
    /// lines inside `web:` and optional extra top-level sections.
    fn yaml(web_extra: &str, sections: &str) -> String {
        format!(
            "database:\n  url: postgresql://localhost/test\nweb:\n  session_key: \"{}\"\n{web_extra}{sections}",
            "a5".repeat(64)
        )
    }

    fn config_dir() -> std::path::PathBuf {
        std::env::temp_dir().join("lfsplanet-settings")
    }

    fn load(sections: &str) -> Settings {
        Settings::from_yaml(&yaml("", sections), &config_dir()).unwrap()
    }

    #[test]
    fn relative_paths_are_resolved_from_the_config_directory() {
        let settings = load(
            "hotlaps:\n  installation_root: lfs\n  runtime:\n    wine_prefix: prefix\nstorage:\n  object_store_root: objects\n",
        );
        assert_eq!(
            settings.hotlaps.installation_root.path(),
            config_dir().join("lfs")
        );
        assert_eq!(
            settings.hotlaps.installer_cache_root(),
            config_dir().join("lfs/.cache/installers")
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            settings.hotlaps.runtime.wine_prefix.as_path(),
            config_dir().join("prefix")
        );
        assert_eq!(
            settings.storage.object_store_root,
            StorageLocation::Local(config_dir().join("objects"))
        );
    }
}
