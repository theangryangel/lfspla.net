//! Persistence handle for ZINC's live in-game handlers.
//!
//! Reads run on demand off the dispatch loop via `Effects::keyed_task` so ZINC
//! never preloads all historical players and never blocks InSim packets.
//! Finished races are handed to a single background [`Writer`] task in order; a
//! failed write is logged and skipped so racing never waits on the database.

use insim::core::track::Track;
use lfsplanet_core::models::player::Model as Player;
use sea_orm::DatabaseConnection;
use time::OffsetDateTime;
use tokio::{sync::mpsc, task::JoinHandle};

pub(crate) use super::ui::top::TopTarget;
use super::{
    replays::SavedReplay,
    ui::{
        dialog::paginate,
        top::{TopEntry, TopPage},
    },
    zinc::driver::Driver,
};
use lfsplanet_zinc::{
    MirrorZincReplay,
    models::{PlayerZincStats, stats},
    services::record::{DriverName, RaceRecord, Writer, display_name},
};

/// Maximum gap between a race ending and LFS logging its saved replay.
const REPLAY_MATCH_WINDOW: time::Duration = time::Duration::minutes(5);

#[derive(Debug)]
enum StoreCommand {
    RecordRace {
        race: RaceRecord,
        replay: Option<SavedReplay>,
    },
    AttachReplay(SavedReplay),
}

#[derive(Debug, Clone, Copy)]
struct LastRound {
    id: i64,
    track: Track,
    ended_at: OffsetDateTime,
    has_replay: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Store {
    database: Option<DatabaseConnection>,
    writer: Option<mpsc::UnboundedSender<StoreCommand>>,
    #[cfg(test)]
    recorded_races: Option<mpsc::UnboundedSender<RaceRecord>>,
}

impl Store {
    /// Connect reads to `database` and spawn the ordered background writer.
    /// The writer task runs until every [`Store`] clone is dropped.
    pub(crate) fn spawn(
        database: DatabaseConnection,
        mirror_replays: bool,
    ) -> (Self, JoinHandle<()>) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut writer = Writer::new(database.clone());
        let writer_db = database.clone();
        let task = tokio::spawn(async move {
            let mut last_round: Option<LastRound> = None;
            while let Some(command) = receiver.recv().await {
                match command {
                    StoreCommand::RecordRace { race, replay } => {
                        let track = race.track;
                        let ended_at = race.ended_at;
                        match writer.write_race(race).await {
                            Ok(round_id) => {
                                last_round = Some(LastRound {
                                    id: round_id,
                                    track,
                                    ended_at,
                                    has_replay: replay.is_some(),
                                });
                                if let Some(replay) = replay
                                    && mirror_replays
                                {
                                    enqueue_replay_mirror(&writer_db, round_id, &replay).await;
                                }
                            }
                            Err(error) => {
                                tracing::error!(
                                    error = format!("{error:#}"),
                                    "failed to record race"
                                );
                            }
                        }
                    }
                    StoreCommand::AttachReplay(replay) => {
                        let Some(round) = &mut last_round else {
                            tracing::debug!(
                                key = %replay.key,
                                "ignoring saved replay with no preceding recorded race"
                            );
                            continue;
                        };
                        let within_window =
                            (replay.observed_at - round.ended_at).abs() <= REPLAY_MATCH_WINDOW;
                        if round.has_replay || round.track != replay.track || !within_window {
                            tracing::debug!(
                                key = %replay.key,
                                track = %replay.track,
                                last_round = round.id,
                                last_track = %round.track,
                                "ignoring saved replay that does not match last recorded race"
                            );
                            continue;
                        }
                        match writer.set_replay_key(round.id, &replay.key).await {
                            Ok(updated) => {
                                round.has_replay = true;
                                if updated {
                                    tracing::info!(
                                        round = round.id,
                                        key = %replay.key,
                                        "attached replay key to recorded race"
                                    );
                                    if mirror_replays {
                                        enqueue_replay_mirror(&writer_db, round.id, &replay).await;
                                    }
                                }
                            }
                            Err(error) => {
                                tracing::error!(
                                    round = round.id,
                                    key = %replay.key,
                                    error = format!("{error:#}"),
                                    "failed to attach replay key"
                                );
                            }
                        }
                    }
                }
            }
        });
        (
            Self {
                database: Some(database),
                writer: Some(sender),
                #[cfg(test)]
                recorded_races: None,
            },
            task,
        )
    }

    /// A store backed by PostgreSQL for read tests, without a writer task.
    #[cfg(test)]
    pub(crate) fn postgres(database: DatabaseConnection) -> Self {
        Self {
            database: Some(database),
            writer: None,
            recorded_races: None,
        }
    }

    /// A store without a database that captures recorded races, for unit tests.
    #[cfg(test)]
    pub(crate) fn recording() -> (Self, mpsc::UnboundedReceiver<RaceRecord>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (
            Self {
                database: None,
                writer: None,
                recorded_races: Some(sender),
            },
            receiver,
        )
    }

    pub(crate) fn has_database(&self) -> bool {
        self.database.is_some()
    }

    fn db(&self) -> anyhow::Result<&DatabaseConnection> {
        self.database
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("store has no database"))
    }

    /// Queue a finished race for the background writer. Drops it if disabled.
    pub(crate) fn record_race(&self, race: RaceRecord, replay: Option<SavedReplay>) {
        #[cfg(test)]
        if let Some(sender) = &self.recorded_races {
            let _ = sender.send(race);
            return;
        }
        if let Some(sender) = &self.writer
            && sender
                .send(StoreCommand::RecordRace { race, replay })
                .is_err()
        {
            tracing::error!("the zinc writer has stopped; a race was lost");
        }
    }

    /// Queue an observed replay key to attach to the last recorded race.
    pub(crate) fn attach_replay(&self, replay: SavedReplay) {
        if let Some(sender) = &self.writer
            && sender.send(StoreCommand::AttachReplay(replay)).is_err()
        {
            tracing::error!("the zinc writer has stopped; a replay key was lost");
        }
    }

    /// Upsert the connecting player and load only their points and incident counts.
    pub(crate) async fn load_driver(&self, driver: &DriverName) -> anyhow::Result<Driver> {
        let database = self.db()?;
        let player = Player::record_seen(database, &driver.uname, &display_name(driver)).await?;
        let totals = stats::driver_totals(database, player.id).await?;
        Ok(Driver {
            points: to_u32(totals.points),
            yellows: to_u32(totals.yellows),
            collisions: to_u32(totals.collisions),
            safety_rating: totals.safety_rating,
        })
    }

    /// Load one page of `!top` / `!rank` standings from PostgreSQL.
    pub(crate) async fn load_top(
        &self,
        uname: &str,
        target: TopTarget,
        per_page: usize,
    ) -> anyhow::Result<TopPage> {
        let database = self.db()?;
        let me_page = match Player::find_by_username(database, uname).await? {
            Some(player) => player
                .zinc_standing(database)
                .await?
                .and_then(|row| usize::try_from(row.position).ok())
                .map(|pos| pos.saturating_sub(1) / per_page),
            None => None,
        };
        let requested_page = match target {
            TopTarget::Page(page) => page,
            TopTarget::Me => me_page.unwrap_or(0),
        };
        let limit = u64::try_from(per_page).unwrap_or(u64::MAX);
        let offset = u64::try_from(requested_page.saturating_mul(per_page)).unwrap_or(u64::MAX);
        let (mut rows, total) = stats::standings_page(database, limit, offset).await?;
        let total_usize = usize::try_from(total).unwrap_or(usize::MAX);
        let (clamped_page, pages) = paginate(total_usize, per_page, requested_page);
        if clamped_page != requested_page && total > 0 {
            let clamped_offset =
                u64::try_from(clamped_page.saturating_mul(per_page)).unwrap_or(u64::MAX);
            rows = stats::standings_page(database, limit, clamped_offset)
                .await?
                .0;
        }
        let entries = rows
            .into_iter()
            .map(|row| TopEntry {
                position: usize::try_from(row.position).unwrap_or(usize::MAX),
                uname: row.uname,
                points: to_u32(row.points),
                safety_rating: row.safety_rating,
            })
            .collect();
        Ok(TopPage {
            page: clamped_page,
            pages,
            entries,
            me_uname: uname.to_owned(),
            me_page,
        })
    }
}

async fn enqueue_replay_mirror(database: &DatabaseConnection, round_id: i64, replay: &SavedReplay) {
    if let Err(error) =
        MirrorZincReplay::enqueue(database, round_id, replay.key.clone(), replay.observed_at).await
    {
        tracing::warn!(
            round = round_id,
            key = %replay.key,
            error = format!("{error:#}"),
            "failed to enqueue race replay mirror job"
        );
    }
}

fn to_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use insim::{core::vehicle::Vehicle, insim::RaceConfirmFlags};
    use lfsplanet_zinc::{
        models::{entry::EntryStatus, incident::IncidentKind},
        race_length::RaceLength,
        safety::SafetyMode,
        services::record::{EntryRecord, IncidentRecord},
    };
    use sea_orm::SqlxPostgresConnector;

    use super::*;

    fn driver(uname: &str) -> DriverName {
        DriverName {
            uname: uname.into(),
            pname: format!("^7{uname}"),
        }
    }

    fn entry(uname: &str, position: Option<u8>, points: u32) -> EntryRecord {
        EntryRecord {
            driver: driver(uname),
            vehicle: Vehicle::Xrg,
            zinc_vehicle_id: None,
            class: None,
            class_position: None,
            grid_position: Some(2),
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
            points,
            safety_delta: if position.is_some() { 14 } else { -3 },
        }
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn loads_driver_totals_and_leaderboard_pages(pool: sqlx::PgPool) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;

        let now = OffsetDateTime::now_utc();
        let mut writer = Writer::new(database.clone());
        writer
            .write_race(RaceRecord {
                upvotes: 0,
                downvotes: 0,
                combo_id: None,
                track: "BL1".parse()?,
                layout: Some("Club".into()),
                length: RaceLength::Laps(3),
                safety_mode: SafetyMode::Standard,
                replay_key: None,
                started_at: now - time::Duration::minutes(5),
                ended_at: now,
                entries: vec![entry("bob", Some(1), 1), entry("amy", None, 0)],
                incidents: vec![
                    IncidentRecord {
                        driver: driver("bob"),
                        other: None,
                        kind: IncidentKind::YellowFlag,
                        lap: Some(2),
                        at: now,
                        closing_speed: None,
                        detail: None,
                    },
                    IncidentRecord {
                        driver: driver("amy"),
                        other: Some(driver("cat")),
                        kind: IncidentKind::Collision,
                        lap: Some(2),
                        at: now,
                        closing_speed: Some(4.5),
                        detail: None,
                    },
                ],
            })
            .await?;
        writer
            .write_race(RaceRecord {
                upvotes: 0,
                downvotes: 0,
                combo_id: None,
                track: "BL1".parse()?,
                layout: Some("Club".into()),
                length: RaceLength::Laps(3),
                safety_mode: SafetyMode::Standard,
                replay_key: None,
                started_at: now - time::Duration::minutes(2),
                ended_at: now,
                entries: vec![entry("amy", Some(1), 1), entry("bob", Some(2), 1)],
                incidents: vec![],
            })
            .await?;

        let store = Store::postgres(database);
        let bob_driver = store.load_driver(&driver("bob")).await?;
        let amy_driver = store.load_driver(&driver("amy")).await?;
        assert_eq!(
            (bob_driver.points, bob_driver.yellows, bob_driver.collisions),
            (2, 1, 0)
        );
        assert_eq!(
            (amy_driver.points, amy_driver.yellows, amy_driver.collisions),
            (1, 0, 1)
        );

        let amy_me = store.load_top("amy", TopTarget::Me, 1).await?;
        assert_eq!((amy_me.page, amy_me.pages, amy_me.me_page), (1, 2, Some(1)));
        assert_eq!(amy_me.entries.len(), 1);
        assert_eq!(amy_me.entries[0].uname, "amy");

        let cat_me = store.load_top("cat", TopTarget::Me, 8).await?;
        assert_eq!((cat_me.page, cat_me.me_page), (0, None));

        let top = store.load_top("bob", TopTarget::Page(0), 8).await?;
        assert_eq!(top.entries.len(), 2);
        assert_eq!(top.me_page, Some(0));
        assert_eq!(top.entries[0].uname, "bob");
        assert_eq!(top.entries[1].uname, "amy");
        Ok(())
    }
}
