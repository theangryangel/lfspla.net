//! A seeded ZINC combo: pairs a [`super::track::Model`] with race length,
//! rules, optional time-of-day override, and allowed vehicles/classes.

use anyhow::{Context, anyhow};
use insim_extra::kitcar::director::{Combo, ComboVehicle, Layout};
use sea_orm::entity::prelude::*;
use serde::Deserialize;

use super::track as zinc_track;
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
    pub min_safety_rating: Option<i16>,
    pub min_players: Option<i16>,
    pub enabled: bool,
    pub weight: f64,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Effective safety policy for this combo, falling back to `track`.
    pub fn effective_safety_mode(&self, track: &zinc_track::Model) -> SafetyMode {
        self.safety_mode.unwrap_or(track.safety_mode)
    }
    /// Convert this stored combo, its [`zinc_track::Model`], an optional
    /// fallback track display name, and its allowed vehicles (with optional
    /// handicaps) into an `insim_extra` director [`Combo`].
    pub fn to_director_combo(
        &self,
        track: &zinc_track::Model,
        fallback_track_name: Option<&str>,
        vehicles: impl IntoIterator<Item = impl Into<ComboVehicle>>,
    ) -> anyhow::Result<Combo> {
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

        let mut combo = Combo::untimed(track.track_id.0)
            .laps(length.into())
            .start(start.into())
            .must_pit(self.must_pit)
            .vehicles(vehicles)
            .times(times.into_iter().map(TimeSetting::to_time_of_day))
            .races(races);
        combo.wind = wind;
        if let Some(layout) = &track.layout {
            combo = combo.layout(Layout::Axload(layout.clone()));
        }
        if let Some(name) = track.name.as_deref().or(fallback_track_name) {
            combo = combo.name(name);
        }
        Ok(combo)
    }
}
