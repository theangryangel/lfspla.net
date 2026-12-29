//! Composes every crate's catalogue kinds into one seeding batch.
//!
//! [`Document`] lists every `kind` a catalogue file may have, so each file is
//! parsed once and serde rejects unknown kinds. Shared kinds belong to
//! [`lfsplanet_core::catalogue`], `Era` to hotlaps and `CommunityCard` to the
//! web application, and each crate validates its own. The batch applies in one
//! transaction, shared kinds first, as the others reference them.

use crate::community_card::catalogue::{self as cards, CommunityCardDefinition, SourceCard};
use anyhow::ensure;
use lfsplanet_core::catalogue::{
    self as core, CatalogueDefinition, SourceDefinition, badges::BadgeDefinition,
    locations::LocationDefinition, vehicles::VehicleDefinition,
};
use lfsplanet_hotlaps::{
    era_slug::EraSlug,
    models::era::definition::EraDefinition,
    services::catalogue::{self as eras, EraSource, PendingEras, eras::EraChange},
};
use lfsplanet_zinc::services::catalogue::{
    self as zinc, SourceClasses, SourceEvent, SourceTrack, ZincClassesDefinition,
    ZincEventDefinition, ZincTrackDefinition,
};
use object_store::ObjectStore;
use sea_orm::{DatabaseConnection, DatabaseTransaction};
use std::path::{Path, PathBuf};

/// Every catalogue document kind, tagged by `kind`.
#[derive(serde::Deserialize)]
#[serde(tag = "kind")]
enum Document {
    Badge(BadgeDefinition),
    Location(LocationDefinition),
    Vehicle(VehicleDefinition),
    Era(EraDefinition),
    CommunityCard(CommunityCardDefinition),
    ZincClasses(ZincClassesDefinition),
    ZincTrack(ZincTrackDefinition),
    ZincEvent(ZincEventDefinition),
}

/// Loaded and validated documents, grouped by owning crate.
#[derive(Default)]
pub(crate) struct Batch {
    core: Vec<SourceDefinition<CatalogueDefinition>>,
    eras: Vec<EraSource>,
    cards: Vec<SourceCard>,
    zinc_classes: Vec<SourceClasses>,
    zinc_tracks: Vec<SourceTrack>,
    zinc_events: Vec<SourceEvent>,
}

/// Load and validate every file before the catalogue changes.
pub(crate) fn load(paths: &[PathBuf]) -> anyhow::Result<Batch> {
    ensure!(
        paths.iter().all(|path| path != Path::new("-")),
        "stdin is not supported; supply catalogue YAML file paths"
    );
    let mut batch = Batch::default();
    for path in paths {
        let source = path.clone();
        match core::load::document::<Document>(path)? {
            Document::Badge(definition) => batch.core.push(SourceDefinition {
                source,
                definition: CatalogueDefinition::Badge(definition),
            }),
            Document::Location(definition) => batch.core.push(SourceDefinition {
                source,
                definition: CatalogueDefinition::Location(definition),
            }),
            Document::Vehicle(definition) => batch.core.push(SourceDefinition {
                source,
                definition: CatalogueDefinition::Vehicle(definition),
            }),
            Document::Era(definition) => batch.eras.push(SourceDefinition { source, definition }),
            Document::CommunityCard(definition) => {
                batch.cards.push(SourceDefinition { source, definition });
            }
            Document::ZincClasses(definition) => {
                batch
                    .zinc_classes
                    .push(SourceDefinition { source, definition });
            }
            Document::ZincTrack(definition) => {
                batch
                    .zinc_tracks
                    .push(SourceDefinition { source, definition });
            }
            Document::ZincEvent(definition) => {
                batch
                    .zinc_events
                    .push(SourceDefinition { source, definition });
            }
        }
    }
    core::load::validate(&batch.core)?;
    eras::load::prepare(&mut batch.eras)?;
    cards::validate(&batch.cards)?;
    zinc::validate(&batch.zinc_classes, &batch.zinc_tracks)?;
    zinc::validate_events(&batch.zinc_events)?;
    Ok(batch)
}

/// What a batch changed (or would change, in a dry run).
pub(crate) struct Applied {
    pub(crate) core: core::Applied,
    pub(crate) eras: Vec<EraSlug>,
    pub(crate) cards: Vec<String>,
    pub(crate) zinc: zinc::Applied,
}

/// A batch applied inside a caller's transaction, with era badge rebuilds outstanding.
pub(crate) struct Pending {
    core: core::Applied,
    eras: PendingEras,
    cards: Vec<String>,
    zinc: zinc::Applied,
}

impl Pending {
    /// What changed, without running the post-commit era work. For dry runs.
    pub(crate) fn applied(self) -> Applied {
        Applied {
            core: self.core,
            eras: self.eras.applied,
            cards: self.cards,
            zinc: self.zinc,
        }
    }

    /// Rebuild badges for changed eras. Call after the caller's transaction commits.
    pub(crate) async fn finish(self, database: &DatabaseConnection) -> anyhow::Result<Applied> {
        Ok(Applied {
            core: self.core,
            eras: self.eras.finish(database).await?,
            cards: self.cards,
            zinc: self.zinc,
        })
    }
}

/// Apply a batch inside the caller's transaction, which must already hold
/// [`lfsplanet_core::db::lock_catalogue_write`]. `review` sees era changes
/// before they persist.
pub(crate) async fn apply_in(
    transaction: &DatabaseTransaction,
    batch: &Batch,
    object_store: Option<&dyn ObjectStore>,
    dry_run: bool,
    review: impl FnOnce(&[EraChange]) -> anyhow::Result<()>,
) -> anyhow::Result<Pending> {
    let core = core::seed_in(transaction, &batch.core, object_store, dry_run).await?;
    let cards = cards::apply(transaction, &batch.cards, object_store, dry_run).await?;
    // Always runs: it also checks ranking badge references the shared kinds may break.
    let eras = eras::seed_in(transaction, &batch.eras, dry_run, review).await?;
    let mut zinc = zinc::apply(transaction, &batch.zinc_classes, &batch.zinc_tracks).await?;
    zinc.events = zinc::apply_events(transaction, &batch.zinc_events).await?;
    Ok(Pending {
        core,
        eras,
        cards,
        zinc,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(directory: &Path, name: &str, body: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn each_kind_is_routed_to_its_owning_crate() {
        let directory = tempfile::tempdir().unwrap();
        let era = lfsplanet_hotlaps::models::era::definition::test_definitions().remove(0);
        let era = serde_saphyr::to_string(
            &lfsplanet_hotlaps::services::catalogue::EraDocument::Era(era),
        )
        .unwrap();
        let paths = [
            write(directory.path(), "vehicle.yaml", "kind: Vehicle\nid: XFG\n"),
            write(
                directory.path(),
                "location.yaml",
                "kind: Location\nid: BL\nname: Blackwood\n",
            ),
            write(directory.path(), "era.yaml", &era),
            write(
                directory.path(),
                "card.yaml",
                "kind: CommunityCard\nid: test-card\ntitle: Test card\ncontent:\n  type: announcement\n  body: Hello\n",
            ),
        ];
        let batch = load(&paths).unwrap();
        assert_eq!(batch.core.len(), 2);
        assert_eq!(batch.eras.len(), 1);
        assert_eq!(batch.cards.len(), 1);
    }

    #[test]
    fn era_and_track_assets_validate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut paths = Vec::new();
        for dir in ["tracks", "vehicles", "eras"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "yaml") {
                    paths.push(path);
                }
            }
        }
        let batch = load(&paths).unwrap();
        assert!(!batch.core.is_empty());
        assert!(!batch.eras.is_empty());
        let latest = batch
            .eras
            .iter()
            .find(|era| era.definition.id.as_str() == "2026-08-26")
            .expect("2026-08-26 era exists");
        assert!(latest.definition.charts.is_some());
    }

    #[test]
    fn zinc_assets_validate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/zinc");
        let mut paths = vec![root.join("classes.yaml")];
        for dir in ["tracks", "events"] {
            let folder = root.join(dir);
            if !folder.exists() {
                continue;
            }
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "yaml") {
                    paths.push(path);
                }
            }
        }
        let batch = load(&paths).unwrap();
        assert_eq!(batch.zinc_classes.len(), 1);
        assert!(!batch.zinc_tracks.is_empty());
        assert!(
            batch
                .zinc_tracks
                .iter()
                .any(|t| !t.definition.combos.is_empty())
        );
    }
}
