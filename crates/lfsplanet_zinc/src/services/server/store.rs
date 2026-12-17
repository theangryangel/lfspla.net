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

use super::{
    replays::{ReplayFetcher, SavedReplay},
    ui::{
        dialog::paginate,
        rank::{Standing, next_unlock},
        top::{TopEntry, TopPage},
    },
    zinc::licence::{Driver, Ladder},
};
use crate::{
    models::{PlayerZincStats, stats},
    safety::SAFETY_NEUTRAL,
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
        replay_fetcher: Option<ReplayFetcher>,
    ) -> (Self, JoinHandle<()>) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut writer = Writer::new(database.clone());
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
                                    && let Some(fetcher) = &replay_fetcher
                                {
                                    fetcher.spawn(round_id, replay);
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
                                    if let Some(fetcher) = &replay_fetcher {
                                        fetcher.spawn(round.id, replay);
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

    /// Load one driver's rank card from PostgreSQL.
    pub(crate) async fn load_rank(&self, uname: &str, ladder: &Ladder) -> anyhow::Result<Standing> {
        let database = self.db()?;
        let of = usize::try_from(stats::ranked_count(database).await?).unwrap_or(usize::MAX);
        let (position, driver) = match Player::find_by_username(database, uname).await? {
            None => (None, Driver::default()),
            Some(player) => {
                let (standing, incidents) = tokio::try_join!(
                    player.zinc_standing(database),
                    player.zinc_incident_counts(database),
                )?;
                let position = standing
                    .as_ref()
                    .and_then(|row| usize::try_from(row.position).ok());
                let driver = Driver {
                    points: standing.as_ref().map_or(0, |row| to_u32(row.points)),
                    yellows: to_u32(incidents.yellow_flags),
                    collisions: to_u32(incidents.collisions),
                    safety_rating: standing
                        .as_ref()
                        .map_or(SAFETY_NEUTRAL, |row| row.safety_rating),
                };
                (position, driver)
            }
        };
        Ok(Standing {
            position,
            of,
            points: driver.points,
            yellows: driver.yellows,
            collisions: driver.collisions,
            safety_rating: driver.safety_rating,
            next_unlock: next_unlock(ladder, &driver),
            classes: driver.unlocked_classes(ladder),
        })
    }

    /// Load one page of `!top` standings from PostgreSQL.
    pub(crate) async fn load_top(&self, page: usize, per_page: usize) -> anyhow::Result<TopPage> {
        let database = self.db()?;
        let limit = u64::try_from(per_page).unwrap_or(u64::MAX);
        let offset = u64::try_from(page.saturating_mul(per_page)).unwrap_or(u64::MAX);
        let (mut rows, total) = stats::standings_page(database, limit, offset).await?;
        let total_usize = usize::try_from(total).unwrap_or(usize::MAX);
        let (clamped_page, pages) = paginate(total_usize, per_page, page);
        if clamped_page != page && total > 0 {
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
            })
            .collect();
        Ok(TopPage {
            page: clamped_page,
            pages,
            entries,
        })
    }
}

fn to_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}
