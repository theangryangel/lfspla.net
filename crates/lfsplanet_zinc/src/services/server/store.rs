//! Persistence handle for ZINC's live in-game handlers.
//!
//! Reads run on demand off the dispatch loop via `Effects::keyed_task` so ZINC
//! never preloads all historical players and never blocks InSim packets.
//! Finished races are handed to a single background [`Writer`] task in order; a
//! failed write is logged and skipped so racing never waits on the database.

use lfsplanet_core::models::player::Model as Player;
use sea_orm::DatabaseConnection;
use tokio::{sync::mpsc, task::JoinHandle};

use super::{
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

#[derive(Debug, Clone, Default)]
pub(crate) struct Store {
    database: Option<DatabaseConnection>,
    writer: Option<mpsc::UnboundedSender<RaceRecord>>,
}

impl Store {
    /// Connect reads to `database` and spawn the ordered background writer.
    /// The writer task runs until every [`Store`] clone is dropped.
    pub(crate) fn spawn(database: DatabaseConnection) -> (Self, JoinHandle<()>) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut writer = Writer::new(database.clone());
        let task = tokio::spawn(async move {
            while let Some(race) = receiver.recv().await {
                if let Err(error) = writer.write_race(race).await {
                    tracing::error!(error = format!("{error:#}"), "failed to record race");
                }
            }
        });
        (
            Self {
                database: Some(database),
                writer: Some(sender),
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
        }
    }

    /// A store without a database that captures recorded races, for unit tests.
    #[cfg(test)]
    pub(crate) fn recording() -> (Self, mpsc::UnboundedReceiver<RaceRecord>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (
            Self {
                database: None,
                writer: Some(sender),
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
    pub(crate) fn record_race(&self, race: RaceRecord) {
        if let Some(sender) = &self.writer
            && sender.send(race).is_err()
        {
            tracing::error!("the zinc writer has stopped; a race was lost");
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
