//! Writes finished ZINC races to the database.
//!
//! A race arrives whole, once it has results, and is written in one
//! transaction. [`Writer`] resolves usernames to players itself, upserting them
//! as it goes.

use std::{collections::HashMap, time::Duration};

use insim::{
    core::{track::Track, vehicle::Vehicle},
    insim::RaceConfirmFlags,
};
use lfsplanet_core::{models::player::Model as Player, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, FromQueryResult, Statement,
    TransactionTrait,
};
use time::OffsetDateTime;

use crate::{
    models::{
        entry::{self, EntryStatus},
        incident::{self, IncidentKind},
        round,
    },
    race_length::RaceLength,
    safety::{SAFETY_NEUTRAL, SafetyMode, apply_delta},
};

/// A human driver, by LFS username and the display name they last used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverName {
    pub uname: String,
    pub pname: String,
}

/// A race that ended with results.
#[derive(Debug, Clone)]
pub struct RaceRecord {
    pub upvotes: i32,
    pub downvotes: i32,
    pub combo_id: Option<String>,
    pub track: Track,
    pub layout: Option<String>,
    pub length: RaceLength,
    pub safety_mode: SafetyMode,
    pub replay_key: Option<String>,
    pub started_at: OffsetDateTime,
    pub ended_at: OffsetDateTime,
    pub entries: Vec<EntryRecord>,
    pub incidents: Vec<IncidentRecord>,
}

/// One driver's race.
#[derive(Debug, Clone)]
pub struct EntryRecord {
    pub driver: DriverName,
    pub vehicle: Vehicle,
    /// The `zinc_vehicle` variant matched for this entrant, if any.
    pub zinc_vehicle_id: Option<String>,
    /// The per-combo class label for this entrant, if any.
    pub class: Option<String>,
    /// Classified finishing position within `class` (from 1), if applicable.
    pub class_position: Option<u8>,
    /// From 1.
    pub grid_position: Option<u8>,
    pub status: EntryStatus,
    /// From 1.
    pub finish_position: Option<u8>,
    pub confirm: Option<RaceConfirmFlags>,
    pub race_time: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// From 1.
    pub best_lap_number: Option<u16>,
    pub laps_done: u16,
    pub pit_stops: usize,
    pub points: u32,
    /// Safety rating change for this race in hundredths.
    pub safety_delta: i16,
}

/// Something that happened to a driver while racing.
#[derive(Debug, Clone)]
pub struct IncidentRecord {
    pub driver: DriverName,
    pub other: Option<DriverName>,
    pub kind: IncidentKind,
    /// From 1.
    pub lap: Option<u16>,
    pub at: OffsetDateTime,
    /// Metres per second.
    pub closing_speed: Option<f32>,
    pub detail: Option<serde_json::Value>,
}

/// Writes finished races in order, caching resolved player ids.
pub struct Writer {
    database: DatabaseConnection,
    /// Player ids by lower-case username.
    players: HashMap<String, i64>,
}

impl Writer {
    pub fn new(database: DatabaseConnection) -> Self {
        Self {
            database,
            players: HashMap::new(),
        }
    }

    /// Write the race, its entries and incidents, all or nothing. Players are
    /// upserted first, outside the transaction, so the ids cached for them
    /// always exist.
    pub async fn write_race(&mut self, race: RaceRecord) -> anyhow::Result<i64> {
        for entry in &race.entries {
            let _ = self.player(&entry.driver).await?;
        }
        for incident in &race.incidents {
            let _ = self.player(&incident.driver).await?;
            if let Some(other) = &incident.other {
                let _ = self.player(other).await?;
            }
        }

        let transaction = self.database.begin().await?;
        let entry_player_ids: Vec<i64> = race
            .entries
            .iter()
            .map(|entry| self.cached_player_id(&entry.driver.uname))
            .collect();
        let prev_safety = latest_safety_ratings(&transaction, &entry_player_ids).await?;

        let round = insert_round(&transaction, &race).await?;

        let entries: Vec<_> = race
            .entries
            .into_iter()
            .map(|entry| {
                let player_id = self.cached_player_id(&entry.driver.uname);
                let before = prev_safety
                    .get(&player_id)
                    .copied()
                    .unwrap_or(SAFETY_NEUTRAL);
                let after = apply_delta(before, entry.safety_delta);
                entry::ActiveModel {
                    round_id: Set(round.id),
                    player_id: Set(player_id),
                    vehicle_id: Set(VehicleId(entry.vehicle)),
                    zinc_vehicle_id: Set(entry.zinc_vehicle_id),
                    class: Set(entry.class),
                    class_position: Set(entry.class_position.map(i16::from)),
                    grid_position: Set(entry.grid_position.map(i16::from)),
                    status: Set(entry.status),
                    finish_position: Set(entry.finish_position.map(i16::from)),
                    confirm_flags: Set(entry.confirm.map(|flags| flags.bits().into())),
                    race_time_ms: Set(entry.race_time.map(millis)),
                    best_lap_ms: Set(entry.best_lap.map(millis)),
                    best_lap_number: Set(entry
                        .best_lap_number
                        .map(|lap| i16::try_from(lap).unwrap_or(i16::MAX))),
                    laps_done: Set(entry.laps_done.into()),
                    pit_stops: Set(i32::try_from(entry.pit_stops).unwrap_or(i32::MAX)),
                    points: Set(i32::try_from(entry.points).unwrap_or(i32::MAX)),
                    safety_delta: Set(entry.safety_delta),
                    safety_after: Set(after),
                }
            })
            .collect();
        if !entries.is_empty() {
            let _ = entry::Entity::insert_many(entries)
                .exec_without_returning(&transaction)
                .await?;
        }

        let incidents: Vec<_> = race
            .incidents
            .into_iter()
            .map(|incident| incident::ActiveModel {
                id: NotSet,
                round_id: Set(round.id),
                player_id: Set(self.cached_player_id(&incident.driver.uname)),
                other_player_id: Set(incident
                    .other
                    .as_ref()
                    .map(|other| self.cached_player_id(&other.uname))),
                kind: Set(incident.kind),
                lap: Set(incident.lap.map(i32::from)),
                occurred_at: Set(incident.at),
                closing_speed: Set(incident.closing_speed),
                detail: Set(incident.detail),
            })
            .collect();
        if !incidents.is_empty() {
            let _ = incident::Entity::insert_many(incidents)
                .exec_without_returning(&transaction)
                .await?;
        }
        transaction.commit().await?;
        tracing::info!(round = round.id, track = %race.track, "race recorded");
        Ok(round.id)
    }

    /// Persist the observed replay key for an already-recorded round if it does
    /// not already have one. Returns `true` if a row was updated.
    pub async fn set_replay_key(&self, round_id: i64, replay_key: &str) -> anyhow::Result<bool> {
        let result = self
            .database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "UPDATE zinc_round
                 SET replay_key = $1
                 WHERE id = $2 AND replay_key IS NULL",
                [replay_key.into(), round_id.into()],
            ))
            .await?;
        Ok(result.rows_affected() > 0)
    }

    fn cached_player_id(&self, uname: &str) -> i64 {
        self.players[&uname.to_lowercase()]
    }

    /// The player's id, upserting them the first time they're seen.
    async fn player(&mut self, driver: &DriverName) -> anyhow::Result<i64> {
        let key = driver.uname.to_lowercase();
        if let Some(id) = self.players.get(&key) {
            return Ok(*id);
        }
        let player =
            Player::record_seen(&self.database, &driver.uname, &display_name(driver)).await?;
        let _ = self.players.insert(key, player.id);
        Ok(player.id)
    }
}

async fn insert_round(
    transaction: &impl ConnectionTrait,
    race: &RaceRecord,
) -> Result<round::Model, sea_orm::DbErr> {
    let (kind, count) = race.length.to_columns();
    round::Entity::insert(round::ActiveModel {
        id: NotSet,
        upvotes: Set(race.upvotes),
        downvotes: Set(race.downvotes),
        combo_id: Set(race.combo_id.clone()),
        track_id: Set(TrackId(race.track)),
        layout: Set(race.layout.clone()),
        race_length_kind: Set(kind.to_owned()),
        race_length: Set(Some(count)),
        safety_mode: Set(race.safety_mode),
        replay_key: Set(race.replay_key.clone()),
        replay_attachment_id: Set(None),
        started_at: Set(race.started_at),
        ended_at: Set(race.ended_at),
    })
    .exec_with_returning(transaction)
    .await
}

/// The in-game name as the website shows it: colours stripped (while escaped
/// markers still mean what they say), then unescaped. The username if that
/// leaves nothing.
pub(crate) fn display_name(driver: &DriverName) -> String {
    use insim::core::string::{colours, escaping};
    let name = escaping::unescape(&colours::strip(&driver.pname))
        .trim()
        .to_owned();
    if name.is_empty() {
        driver.uname.clone()
    } else {
        name
    }
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

#[derive(FromQueryResult)]
struct SafetyRow {
    player_id: i64,
    safety_after: i16,
}

async fn latest_safety_ratings(
    db: &impl ConnectionTrait,
    player_ids: &[i64],
) -> anyhow::Result<HashMap<i64, i16>> {
    if player_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = SafetyRow::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT DISTINCT ON (player_id) player_id, safety_after \
         FROM zinc_round_entry \
         WHERE player_id = ANY($1) \
         ORDER BY player_id, round_id DESC",
        [player_ids.to_vec().into()],
    ))
    .all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.player_id, row.safety_after))
        .collect())
}

#[cfg(test)]
impl EntryRecord {
    pub(crate) fn test_record(uname: &str, position: Option<u8>) -> Self {
        Self {
            driver: DriverName {
                uname: uname.into(),
                pname: uname.into(),
            },
            vehicle: Vehicle::Xrg,
            zinc_vehicle_id: None,
            class: None,
            class_position: None,
            grid_position: None,
            status: if position.is_some() {
                EntryStatus::Finished
            } else {
                EntryStatus::Dnf
            },
            finish_position: position,
            confirm: position.map(|_| RaceConfirmFlags::CONFIRMED),
            race_time: position.map(|_| Duration::from_millis(271_340)),
            best_lap: Some(Duration::from_millis(89_120)),
            best_lap_number: Some(2),
            laps_done: if position.is_some() { 3 } else { 1 },
            pit_stops: 0,
            points: u32::from(position.is_some()),
            safety_delta: if position.is_some() { 14 } else { -3 },
        }
    }
}

#[cfg(test)]
impl RaceRecord {
    pub(crate) fn test_race(
        track: &str,
        layout: Option<&str>,
        entries: Vec<EntryRecord>,
        incidents: Vec<IncidentRecord>,
    ) -> Self {
        Self {
            upvotes: 0,
            downvotes: 0,
            combo_id: None,
            track: track.parse().unwrap(),
            layout: layout.map(str::to_owned),
            length: RaceLength::Laps(3),
            safety_mode: SafetyMode::Standard,
            replay_key: None,
            started_at: OffsetDateTime::now_utc(),
            ended_at: OffsetDateTime::now_utc(),
            entries,
            incidents,
        }
    }
}

#[cfg(test)]
mod tests;
