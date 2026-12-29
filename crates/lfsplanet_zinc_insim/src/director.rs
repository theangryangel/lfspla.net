//! Conversions from stored ZINC domain models into `insim_extra` director
//! and command types.

use anyhow::{Context, anyhow};
use insim_extra::{
    commands::time::{Month as InSimMonth, TimeOfDay},
    director::{AllowedVehicle, DirectorConfig, Handicap, Layout, StartOrder},
};
use lfsplanet_zinc::{
    combo_config::{Month, StartSetting, TimeSetting},
    models::{combo, track as zinc_track, vehicle as zinc_vehicle},
    race_length::RaceLength,
};
use rand::seq::IndexedRandom;
use serde::Deserialize;

/// Convert a ZINC start order setting into an `insim_extra` [`StartOrder`].
pub(crate) fn to_start_order(start: StartSetting) -> StartOrder {
    match start {
        StartSetting::Fixed => StartOrder::Fixed,
        StartSetting::Finish => StartOrder::Finish,
        StartSetting::Reverse => StartOrder::Reverse,
        StartSetting::Random => StartOrder::Random,
    }
}

fn to_insim_month(month: Month) -> InSimMonth {
    match month {
        Month::Jan => InSimMonth::Jan,
        Month::Feb => InSimMonth::Feb,
        Month::Mar => InSimMonth::Mar,
        Month::Apr => InSimMonth::Apr,
        Month::May => InSimMonth::May,
        Month::Jun => InSimMonth::Jun,
        Month::Jul => InSimMonth::Jul,
        Month::Aug => InSimMonth::Aug,
        Month::Sep => InSimMonth::Sep,
        Month::Oct => InSimMonth::Oct,
        Month::Nov => InSimMonth::Nov,
        Month::Dec => InSimMonth::Dec,
    }
}

/// Convert a ZINC time-of-day setting into an `insim_extra` [`TimeOfDay`].
pub(crate) fn to_time_of_day(setting: TimeSetting) -> TimeOfDay {
    match setting {
        TimeSetting::Live => TimeOfDay::live(),
        TimeSetting::Set {
            at,
            date,
            utc,
            speed,
        } => TimeOfDay::Set {
            date: date.map(|date| (date.day, to_insim_month(date.month))),
            at: at.map(|at| (at.hour, at.minute)),
            utc,
            speed,
        },
    }
}

/// Performance handicap for a stored ZINC vehicle variant.
pub(crate) fn vehicle_handicap(vehicle: &zinc_vehicle::Model) -> Handicap {
    Handicap::new(
        u8::try_from(vehicle.h_mass.clamp(0, i16::from(Handicap::MAX_MASS))).unwrap_or(0),
        u8::try_from(
            vehicle
                .h_tres
                .clamp(0, i16::from(Handicap::MAX_INTAKE_RESTRICTION)),
        )
        .unwrap_or(0),
    )
}

/// Convert a stored combo, its [`zinc_track::Model`], and its allowed vehicles
/// into an `insim_extra` [`DirectorConfig`].
pub(crate) fn to_director_config(
    combo: &combo::Model,
    track: &zinc_track::Model,
    vehicles: impl IntoIterator<Item = impl Into<AllowedVehicle>>,
) -> anyhow::Result<DirectorConfig> {
    let length = RaceLength::from_columns(&combo.race_length_kind, Some(combo.race_length))
        .ok_or_else(|| {
            anyhow!(
                "combo {} has invalid race length ({:?}, {})",
                combo.id,
                combo.race_length_kind,
                combo.race_length
            )
        })?;
    let start: StartSetting = combo
        .start_order
        .parse()
        .map_err(|error| anyhow!("combo {} has invalid start_order: {error}", combo.id))?;
    let times = Vec::<TimeSetting>::deserialize(&combo.times)
        .with_context(|| format!("combo {} has invalid times JSON", combo.id))?;
    let races = u32::try_from(combo.races)
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| anyhow!("combo {} has invalid races count {}", combo.id, combo.races))?;
    let wind = u8::try_from(combo.wind)
        .map_err(|_| anyhow!("combo {} has out-of-range wind {}", combo.id, combo.wind))?;

    let time = times.choose(&mut rand::rng()).copied().map(to_time_of_day);
    let mut config = DirectorConfig::untimed(track.track_id.0)
        .laps(length.into())
        .start(to_start_order(start))
        .must_pit(combo.must_pit)
        .vehicles(vehicles)
        .time(time)
        .rounds(races)
        .wind(wind);
    if let Some(layout) = &track.layout {
        config = config.layout(Layout::Axload(layout.clone()));
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use insim::core::{track::Track, vehicle::Vehicle};
    use lfsplanet_core::track_id::TrackId;
    use lfsplanet_zinc::{
        combo_config::{ClockTime, DayMonth},
        safety::SafetyMode,
    };

    #[test]
    fn converts_stored_combo_and_time_settings_to_director_config() {
        let track = zinc_track::Model {
            id: "south-city".into(),
            track_id: TrackId(Track::So1),
            name: Some("South City".into()),
            layout: Some("chicanes".into()),
            author: None,
        };
        let times = vec![TimeSetting::Set {
            at: Some(ClockTime {
                hour: 17,
                minute: 0,
            }),
            date: Some(DayMonth {
                day: 21,
                month: Month::Mar,
            }),
            utc: None,
            speed: 60,
        }];
        let combo = combo::Model {
            id: "south-city-subset".into(),
            zinc_track_id: track.id.clone(),
            race_length_kind: "laps".into(),
            race_length: 5,
            races: 2,
            start_order: "reverse".into(),
            must_pit: true,
            wind: 1,
            weight: 10.0,
            min_players: Some(4),
            safety_mode: SafetyMode::Standard,
            times: serde_json::to_value(times).unwrap(),
            enabled: true,
        };

        let config = to_director_config(&combo, &track, [Vehicle::Uf1, Vehicle::Xfg]).unwrap();
        assert_eq!(config.track, Track::So1);
        assert!(matches!(
            config.layout,
            Some(Layout::Axload(ref layout)) if layout == "chicanes"
        ));
        assert_eq!(
            config.time,
            Some(TimeOfDay::Set {
                date: Some((21, InSimMonth::Mar)),
                at: Some((17, 0)),
                utc: None,
                speed: 60,
            })
        );
    }
}
