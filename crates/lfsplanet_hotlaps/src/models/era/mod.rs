//! Ranking-era persistence entities, policies, and validation queries.

use crate::era_slug::EraSlug;
use crate::installation_id::InstallationId;

use crate::models::chart::{Column as ChartColumn, Entity as ChartEntity};
use lfsplanet_core::models::{
    track::{Column as TrackColumn, Entity as TrackEntity},
    vehicle::{Column as VehicleColumn, Entity as VehicleEntity},
};

use insim_core::{game_version::GameVersion, track::Track, vehicle::Vehicle};

use lfsplanet_game_version_req::GameVersionReq;

#[cfg(any(test, debug_assertions, feature = "test-support"))]
use sea_orm::QueryOrder;
use sea_orm::{ConnectionTrait, QuerySelect, QueryTrait, Select, entity::prelude::*};

mod activity;
mod badges;
mod coverage;
pub mod definition;
mod personal_bests;
mod rankings;
mod stats;

pub use activity::rank_world_record_holders;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "era")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Stable YAML and public API identifier. Database relations use `id`.
    pub slug: EraSlug,
    pub title: String,
    pub description: Option<String>,
    /// Named LFS installation used to validate this era's replays.
    pub installation_id: InstallationId,
    /// LFS replay versions this physics era covers.
    pub version_requirement: GameVersionReq,
    /// UTC instant when this era opens for hotlap uploads (`None` means closed).
    pub opens_at: Option<TimeDateTimeWithTimeZone>,
    /// Optional UTC instant when this era closes for hotlap uploads (exclusive).
    pub closes_at: Option<TimeDateTimeWithTimeZone>,
    #[sea_orm(has_many)]
    pub rankings: HasMany<crate::models::ranking::Entity>,
    #[sea_orm(has_many)]
    pub charts: HasMany<crate::models::chart::Entity>,
    #[sea_orm(has_many)]
    pub hotlaps: HasMany<crate::models::hotlap::Entity>,
    #[sea_orm(has_many)]
    pub player_badges: HasMany<lfsplanet_core::models::badge::Entity>,
}

impl Model {
    /// Resolves the stable YAML/API slug at an application boundary.
    pub async fn find_by_slug(
        database: &impl ConnectionTrait,
        slug: &EraSlug,
    ) -> Result<Option<Self>, DbErr> {
        Entity::find()
            .filter(Column::Slug.eq(slug.clone()))
            .one(database)
            .await
    }

    /// Whether this era is open for hotlap uploads at the given instant.
    pub fn is_open_at(&self, now: time::OffsetDateTime) -> bool {
        self.opens_at.is_some_and(|opens| now >= opens)
            && self.closes_at.is_none_or(|closes| now < closes)
    }

    /// Whether this era is currently open for hotlap uploads.
    pub fn is_open(&self) -> bool {
        self.is_open_at(time::OffsetDateTime::now_utc())
    }

    /// Whether this era covers a replay version.
    pub fn accepts_replay_version(&self, version: &GameVersion) -> bool {
        self.version_requirement.matches(version)
    }

    /// All distinct charts selected in this era.
    #[cfg(any(test, debug_assertions, feature = "test-support"))]
    pub fn combinations(&self) -> Select<ChartEntity> {
        ChartEntity::find()
            .filter(ChartColumn::EraId.eq(self.id))
            .order_by_asc(ChartColumn::TrackId)
            .order_by_asc(ChartColumn::VehicleId)
    }

    /// The mirror of [`Self::vehicles_for_track`]. Mods narrow the catalogue
    /// like anything else, since a mod identifier is a `Vehicle` too.
    pub fn tracks_for_vehicle(
        &self,
        vehicle: Option<&Vehicle>,
        is_drag: Option<bool>,
    ) -> Select<TrackEntity> {
        let mut charts = ChartEntity::find().filter(ChartColumn::EraId.eq(self.id));
        if let Some(vehicle) = vehicle {
            charts = charts.filter(ChartColumn::VehicleId.eq(vehicle.to_string()));
        }
        let mut tracks = TrackEntity::find().filter(
            TrackColumn::Id.in_subquery(
                charts
                    .select_only()
                    .column(ChartColumn::TrackId)
                    .into_query(),
            ),
        );
        if let Some(is_drag) = is_drag {
            tracks = tracks.filter(TrackColumn::IsDrag.eq(is_drag));
        }
        tracks
    }

    pub fn vehicles_for_track(
        &self,
        track: Option<&Track>,
        is_drag: Option<bool>,
    ) -> Select<VehicleEntity> {
        let mut charts = ChartEntity::find().filter(ChartColumn::EraId.eq(self.id));
        if let Some(track) = track {
            charts = charts.filter(ChartColumn::TrackId.eq(track.to_string()));
        }
        if let Some(is_drag) = is_drag {
            charts = charts.filter(
                ChartColumn::TrackId.in_subquery(
                    TrackEntity::find()
                        .select_only()
                        .column(TrackColumn::Id)
                        .filter(TrackColumn::IsDrag.eq(is_drag))
                        .into_query(),
                ),
            );
        }
        VehicleEntity::find()
            .filter(VehicleColumn::Available.eq(true))
            .filter(
                VehicleColumn::Id.in_subquery(
                    charts
                        .select_only()
                        .column(ChartColumn::VehicleId)
                        .into_query(),
                ),
            )
    }

    /// Returns the IDs of all eras that offer at least one drag strip chart.
    pub async fn drag_era_ids(
        database: &impl ConnectionTrait,
    ) -> Result<std::collections::HashSet<i64>, DbErr> {
        let rows = database
            .query_all_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Postgres,
                "SELECT DISTINCT chart.era_id
                 FROM chart
                 JOIN track ON track.id = chart.track_id
                 WHERE track.is_drag",
            ))
            .await?;
        let mut ids = std::collections::HashSet::with_capacity(rows.len());
        for row in rows {
            ids.insert(row.try_get::<i64>("", "era_id")?);
        }
        Ok(ids)
    }

    pub async fn accepting_version(
        database: &impl ConnectionTrait,
        version: &GameVersion,
    ) -> Result<Option<Self>, DbErr> {
        use sea_orm::QueryOrder;
        Ok(Entity::find()
            .order_by_asc(Column::Id)
            .all(database)
            .await?
            .into_iter()
            .find(|era| era.accepts_replay_version(version)))
    }
}
impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use super::*;

    fn era_with_window(
        opens_at: Option<time::OffsetDateTime>,
        closes_at: Option<time::OffsetDateTime>,
    ) -> Model {
        Model {
            id: 1,
            slug: "2026-08-26".parse().unwrap(),
            title: "Test".to_owned(),
            description: None,
            installation_id: "0.8".parse().unwrap(),
            version_requirement: ">=0.8C,<0.9".parse().unwrap(),
            opens_at,
            closes_at,
        }
    }

    #[test]
    fn open_window_semantics() {
        let t0 = time::OffsetDateTime::from_unix_timestamp(1_000).unwrap();
        let t1 = time::OffsetDateTime::from_unix_timestamp(2_000).unwrap();
        let t2 = time::OffsetDateTime::from_unix_timestamp(3_000).unwrap();

        // Both None -> closed.
        let closed = era_with_window(None, None);
        assert!(!closed.is_open_at(t0));

        // Open indefinitely from t1.
        let open_ended = era_with_window(Some(t1), None);
        assert!(!open_ended.is_open_at(t0));
        assert!(open_ended.is_open_at(t1));
        assert!(open_ended.is_open_at(t2));

        // Half-open [t0, t2).
        let bounded = era_with_window(Some(t0), Some(t2));
        assert!(!bounded.is_open_at(t0 - time::Duration::SECOND));
        assert!(bounded.is_open_at(t0));
        assert!(bounded.is_open_at(t1));
        assert!(!bounded.is_open_at(t2));
    }
}
