//! A seeded ZINC combo: pairs a [`super::track::Model`] with race length,
//! rules, optional time-of-day override, and allowed vehicles/classes.

use anyhow::{Context, anyhow};
use insim_extra::director::{AllowedVehicle, DirectorConfig, Layout};
use lfsplanet_core::{
    db::escaped_like::EscapedLike,
    models::track::{self as core_track, location as core_location},
};
use rand::seq::IndexedRandom;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, ExprTrait, Order, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait, Select,
    entity::prelude::*,
    sea_query::{Expr, Func, JoinType, Query, extension::postgres::PgExpr},
};
use serde::Deserialize;

use super::{combo_vehicle, track as zinc_track, vehicle as zinc_vehicle};
use crate::{
    combo_config::{StartSetting, TimeSetting},
    race_length::RaceLength,
    safety::SafetyMode,
};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_combo")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub zinc_track_id: String,
    pub race_length_kind: String,
    pub race_length: i32,
    pub wind: i16,
    pub start_order: String,
    pub must_pit: bool,
    pub races: i32,
    pub times: Option<Json>,
    pub safety_mode: Option<SafetyMode>,
    pub min_players: Option<i16>,
    pub enabled: bool,
    pub weight: f64,
}

impl ActiveModelBehavior for ActiveModel {}

/// Database filters for ZINC combo queries.
pub trait ComboFilter: QueryFilter + Sized {
    /// Only combos enabled for rotation and listing.
    #[must_use]
    fn enabled(self) -> Self {
        self.filter(Column::Enabled.eq(true))
    }

    /// Case-insensitive search across combo id, curated circuit name, layout,
    /// author, track code, base track name, and track location name.
    #[must_use]
    fn matching(self, query: &str) -> Self {
        let query = query.trim();
        if query.is_empty() {
            return self;
        }
        let pattern = EscapedLike::contains(query);
        let matching_tracks = Query::select()
            .column((zinc_track::Entity, zinc_track::Column::Id))
            .from(zinc_track::Entity)
            .join(
                JoinType::InnerJoin,
                core_track::Entity,
                Expr::col((core_track::Entity, core_track::Column::Id))
                    .equals((zinc_track::Entity, zinc_track::Column::TrackId)),
            )
            .join(
                JoinType::InnerJoin,
                core_location::Entity,
                Expr::col((core_location::Entity, core_location::Column::Id))
                    .equals((core_track::Entity, core_track::Column::Location)),
            )
            .cond_where(
                Condition::any()
                    .add(
                        Expr::col((zinc_track::Entity, zinc_track::Column::Name))
                            .ilike(pattern.clone()),
                    )
                    .add(
                        Expr::col((zinc_track::Entity, zinc_track::Column::Layout))
                            .ilike(pattern.clone()),
                    )
                    .add(
                        Expr::col((zinc_track::Entity, zinc_track::Column::Author))
                            .ilike(pattern.clone()),
                    )
                    .add(
                        Expr::col((core_track::Entity, core_track::Column::Id))
                            .ilike(pattern.clone()),
                    )
                    .add(
                        Expr::col((core_track::Entity, core_track::Column::Name))
                            .ilike(pattern.clone()),
                    )
                    .add(
                        Expr::col((core_location::Entity, core_location::Column::Name))
                            .ilike(pattern.clone()),
                    ),
            )
            .to_owned();
        self.filter(
            Condition::any()
                .add(Expr::col(Column::Id).ilike(pattern))
                .add(Expr::col(Column::ZincTrackId).in_subquery(matching_tracks)),
        )
    }

    /// Restrict to combos whose base track belongs to `location` (location code, e.g. `BL`).
    #[must_use]
    fn in_location(self, location: &str) -> Self {
        let location = location.trim().to_ascii_uppercase();
        if location.is_empty() {
            return self;
        }
        let matching_tracks = Query::select()
            .column((zinc_track::Entity, zinc_track::Column::Id))
            .from(zinc_track::Entity)
            .join(
                JoinType::InnerJoin,
                core_track::Entity,
                Expr::col((core_track::Entity, core_track::Column::Id))
                    .equals((zinc_track::Entity, zinc_track::Column::TrackId)),
            )
            .and_where(Expr::col((core_track::Entity, core_track::Column::Location)).eq(location))
            .to_owned();
        self.filter(Column::ZincTrackId.in_subquery(matching_tracks))
    }

    /// Restrict to combos that include at least one vehicle in `class` (case-insensitive).
    #[must_use]
    fn with_class(self, class: &str) -> Self {
        let class = class.trim().to_ascii_lowercase();
        if class.is_empty() {
            return self;
        }
        let matching_combos = combo_vehicle::Entity::find()
            .select_only()
            .column(combo_vehicle::Column::ComboId)
            .join(
                JoinType::InnerJoin,
                combo_vehicle::Entity::belongs_to(zinc_vehicle::Entity)
                    .from(combo_vehicle::Column::ZincVehicleId)
                    .to(zinc_vehicle::Column::Id)
                    .into(),
            )
            .filter(
                Expr::expr(Func::lower(Expr::col((
                    zinc_vehicle::Entity,
                    zinc_vehicle::Column::Class,
                ))))
                .eq(class),
            )
            .into_query();
        self.filter(Column::Id.in_subquery(matching_combos))
    }

    /// Restrict to combos that allow `vehicle` (matching either `zinc_vehicle.id`
    /// or base `zinc_vehicle.vehicle_id`, case-insensitive).
    #[must_use]
    fn with_vehicle(self, vehicle: &str) -> Self {
        let vehicle = vehicle.trim().to_ascii_lowercase();
        if vehicle.is_empty() {
            return self;
        }
        let matching_combos = combo_vehicle::Entity::find()
            .select_only()
            .column(combo_vehicle::Column::ComboId)
            .join(
                JoinType::InnerJoin,
                combo_vehicle::Entity::belongs_to(zinc_vehicle::Entity)
                    .from(combo_vehicle::Column::ZincVehicleId)
                    .to(zinc_vehicle::Column::Id)
                    .into(),
            )
            .filter(
                Condition::any()
                    .add(
                        Expr::expr(Func::lower(Expr::col((
                            zinc_vehicle::Entity,
                            zinc_vehicle::Column::Id,
                        ))))
                        .eq(vehicle.clone()),
                    )
                    .add(
                        Expr::expr(Func::lower(Expr::col((
                            zinc_vehicle::Entity,
                            zinc_vehicle::Column::VehicleId,
                        ))))
                        .eq(vehicle),
                    ),
            )
            .into_query();
        self.filter(Column::Id.in_subquery(matching_combos))
    }
}

impl ComboFilter for Select<Entity> {}

/// Canonical presentation ordering for ZINC combo catalogue queries.
pub trait ComboOrder: QueryOrder + Sized {
    /// Case-insensitive circuit name order, with combo id as a stable tie-break.
    #[must_use]
    fn in_catalogue_order(self) -> Self {
        let circuit_name = Query::select()
            .expr(Func::coalesce([
                Expr::col((zinc_track::Entity, zinc_track::Column::Name)),
                Expr::col((core_track::Entity, core_track::Column::Name)),
            ]))
            .from(zinc_track::Entity)
            .join(
                JoinType::InnerJoin,
                core_track::Entity,
                Expr::col((core_track::Entity, core_track::Column::Id))
                    .equals((zinc_track::Entity, zinc_track::Column::TrackId)),
            )
            .and_where(
                Expr::col((zinc_track::Entity, zinc_track::Column::Id))
                    .equals((Entity, Column::ZincTrackId)),
            )
            .to_owned();
        self.order_by(
            Func::lower(Func::coalesce([
                Expr::SubQuery(None, Box::new(circuit_name.into())),
                Expr::val(""),
            ])),
            Order::Asc,
        )
        .order_by_asc(Column::Id)
    }
}

impl ComboOrder for Select<Entity> {}

impl Model {
    /// Effective safety policy for this combo, falling back to `track`.
    pub fn effective_safety_mode(&self, track: &zinc_track::Model) -> SafetyMode {
        self.safety_mode.unwrap_or(track.safety_mode)
    }
    /// Convert this stored combo, its [`zinc_track::Model`], and its allowed
    /// vehicles (with optional handicaps) into an `insim_extra` [`DirectorConfig`].
    pub fn to_director_config(
        &self,
        track: &zinc_track::Model,
        vehicles: impl IntoIterator<Item = impl Into<AllowedVehicle>>,
    ) -> anyhow::Result<DirectorConfig> {
        let length = RaceLength::from_columns(&self.race_length_kind, Some(self.race_length))
            .ok_or_else(|| {
                anyhow!(
                    "combo {} has invalid race length ({:?}, {})",
                    self.id,
                    self.race_length_kind,
                    self.race_length
                )
            })?;
        let start: StartSetting = self
            .start_order
            .parse()
            .map_err(|error| anyhow!("combo {} has invalid start_order: {error}", self.id))?;
        let raw_times = self.times.as_ref().unwrap_or(&track.times);
        let times = Vec::<TimeSetting>::deserialize(raw_times)
            .with_context(|| format!("combo {} has invalid times JSON", self.id))?;
        let races = u32::try_from(self.races)
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| anyhow!("combo {} has invalid races count {}", self.id, self.races))?;
        let wind = u8::try_from(self.wind)
            .map_err(|_| anyhow!("combo {} has out-of-range wind {}", self.id, self.wind))?;

        let time = times
            .choose(&mut rand::rng())
            .copied()
            .map(TimeSetting::to_time_of_day);
        let mut config = DirectorConfig::untimed(track.track_id.0)
            .laps(length.into())
            .start(start.into())
            .must_pit(self.must_pit)
            .vehicles(vehicles)
            .time(time)
            .rounds(races)
            .wind(wind);
        if let Some(layout) = &track.layout {
            config = config.layout(Layout::Axload(layout.clone()));
        }
        Ok(config)
    }
}
