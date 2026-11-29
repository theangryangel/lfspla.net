//! Writes what happens on the server to the database.
//!
//! ZINC's handlers are synchronous, so they hand each [`Record`] to a
//! [`Recorder`] and carry on. One writer task applies them in order. A race
//! arrives whole, once it has results, and is written in one transaction. The
//! writer resolves usernames to players itself, upserting them as it goes. A
//! failed write is logged and skipped: racing never waits on the database.

use std::{collections::HashMap, time::Duration};

use insim::{
    core::{track::Track, vehicle::Vehicle},
    insim::RaceConfirmFlags,
};
use lfsplanet_core::{models::player::Model as Player, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    DatabaseConnection, EntityTrait, TransactionTrait,
};
use time::OffsetDateTime;
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    models::{
        entry::{self, EntryStatus},
        incident::{self, IncidentKind},
        round,
    },
    race_length::RaceLength,
};

/// A human driver, by LFS username and the display name they last used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverName {
    pub uname: String,
    pub pname: String,
}

/// Something to write.
#[derive(Debug, Clone)]
pub enum Record {
    /// A driver connected.
    Seen(DriverName),
    /// A race that ended with results.
    Race(RaceRecord),
}

/// A race that ended with results.
#[derive(Debug, Clone)]
pub struct RaceRecord {
    pub track: Track,
    pub layout: Option<String>,
    pub length: RaceLength,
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

/// Hands records to the writer. Disabled, it drops them.
#[derive(Debug, Clone, Default)]
pub struct Recorder(Option<mpsc::UnboundedSender<Record>>);

impl Recorder {
    /// A recorder that drops everything, for tests.
    pub fn disabled() -> Self {
        Self(None)
    }

    /// A recorder, and what it sends, for tests.
    #[cfg(test)]
    pub(crate) fn channel() -> (Self, mpsc::UnboundedReceiver<Record>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Self(Some(sender)), receiver)
    }

    pub fn send(&self, record: Record) {
        if let Some(sender) = &self.0
            && sender.send(record).is_err()
        {
            tracing::error!("the zinc writer has stopped; a record was lost");
        }
    }
}

/// Start the writer. It runs until every [`Recorder`] is dropped.
pub fn spawn(database: DatabaseConnection) -> (Recorder, JoinHandle<()>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let task = tokio::spawn(Writer::new(database).run(receiver));
    (Recorder(Some(sender)), task)
}

/// Applies records in order.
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

    async fn run(mut self, mut receiver: mpsc::UnboundedReceiver<Record>) {
        while let Some(record) = receiver.recv().await {
            if let Err(error) = self.apply(record).await {
                tracing::error!(error = format!("{error:#}"), "failed to record");
            }
        }
    }

    pub async fn apply(&mut self, record: Record) -> anyhow::Result<()> {
        match record {
            // Always written, so the display name follows the latest seen.
            Record::Seen(driver) => {
                let player =
                    Player::record_seen(&self.database, &driver.uname, &display_name(&driver))
                        .await?;
                let _ = self.players.insert(driver.uname.to_lowercase(), player.id);
            }
            Record::Race(race) => self.write_race(race).await?,
        }
        Ok(())
    }

    /// The race, its entries and incidents, all or nothing. Players are
    /// upserted first, outside the transaction, so the ids cached for them
    /// always exist.
    async fn write_race(&mut self, race: RaceRecord) -> anyhow::Result<()> {
        let drivers: Vec<DriverName> = race
            .entries
            .iter()
            .map(|entry| entry.driver.clone())
            .chain(race.incidents.iter().flat_map(|incident| {
                std::iter::once(incident.driver.clone()).chain(incident.other.clone())
            }))
            .collect();
        let mut players = HashMap::new();
        for driver in drivers {
            let id = self.player(&driver).await?;
            let _ = players.insert(driver.uname, id);
        }

        let transaction = self.database.begin().await?;
        let (kind, count) = race.length.to_columns();
        let round = round::Entity::insert(round::ActiveModel {
            id: NotSet,
            track_id: Set(TrackId(race.track)),
            layout: Set(race.layout),
            race_length_kind: Set(kind.to_owned()),
            race_length: Set(count),
            started_at: Set(race.started_at),
            ended_at: Set(race.ended_at),
        })
        .exec_with_returning(&transaction)
        .await?;

        let entries = race.entries.iter().map(|entry| entry::ActiveModel {
            round_id: Set(round.id),
            player_id: Set(players[&entry.driver.uname]),
            vehicle_id: Set(VehicleId(entry.vehicle)),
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
        });
        let _ = entry::Entity::insert_many(entries)
            .exec_without_returning(&transaction)
            .await?;

        let incidents = race
            .incidents
            .into_iter()
            .map(|incident| incident::ActiveModel {
                id: NotSet,
                round_id: Set(round.id),
                player_id: Set(players[&incident.driver.uname]),
                other_player_id: Set(incident.other.as_ref().map(|other| players[&other.uname])),
                kind: Set(incident.kind),
                lap: Set(incident.lap.map(i32::from)),
                occurred_at: Set(incident.at),
                closing_speed: Set(incident.closing_speed),
                detail: Set(incident.detail),
            });
        let incidents: Vec<_> = incidents.collect();
        if !incidents.is_empty() {
            let _ = incident::Entity::insert_many(incidents)
                .exec_without_returning(&transaction)
                .await?;
        }
        transaction.commit().await?;
        tracing::info!(round = round.id, track = %race.track, "race recorded");
        Ok(())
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

/// The in-game name as the website shows it: colours stripped (while escaped
/// markers still mean what they say), then unescaped. The username if that
/// leaves nothing.
fn display_name(driver: &DriverName) -> String {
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

#[cfg(test)]
mod tests;
