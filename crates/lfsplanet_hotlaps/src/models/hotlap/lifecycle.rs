//! Persistence for uploaded hotlaps throughout validation.

use super::{HotlapFilter, HotlapState, SOURCE_UPLOAD, SteeringInput};
use crate::{
    game_version::GameVersionCode,
    models::{
        Era, Hotlap,
        era::Entity as EraEntity,
        hotlap::{ActiveModel as HotlapMutation, Column as HotlapColumn, Entity as HotlapEntity},
    },
    player_flags::PlayerFlagsBits,
};
use insim_core::{game_version::GameVersion, track::Track, vehicle::Vehicle};
use lfsplanet_core::milliseconds::Milliseconds;
use lfsplanet_core::models::player::Entity as PlayerEntity;
use lfsplanet_core::{track_id::TrackId, vehicle_id::VehicleId};
use lfsplanet_spr::PlayerFlags;
use sea_orm::{
    ActiveModelTrait,
    ActiveValue::{NotSet, Set},
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, DbErr, EntityTrait, ModelTrait,
    PaginatorTrait, QueryFilter, QuerySelect, Statement, TransactionTrait, TryInsertResult, Value,
};
use std::time::Duration;

/// Structurally parsed values accepted from an SPR upload.
pub struct NewHotlap<'a> {
    pub player_id: i64,
    pub era_id: i64,
    pub track: Track,
    pub vehicle: Vehicle,
    pub raw_vehicle_name: &'a str,
    pub mod_version: Option<u16>,
    pub lap_time: Duration,
    pub split_times: [Duration; 4],
    pub fingerprint: &'a str,
    pub spr_attachment_id: i64,
    /// `None` when the replay's version could not report ABS.
    pub abs_enabled: Option<bool>,
    /// Raw 16-bit player flags for steering, driving aids, and driver side.
    pub player_flags: u16,
    pub wind: Option<super::HotlapWind>,
    pub added_mass: Option<i16>,
    pub intake_restriction: Option<i16>,
    pub game_version: &'a GameVersion,
}

#[derive(Debug, thiserror::Error)]
pub enum InsertError {
    #[error("player already has {outstanding} hotlaps awaiting processing (limit {limit})")]
    QueueFull { outstanding: u64, limit: u64 },
    #[error("replay has already been uploaded")]
    Duplicate,
    #[error("the track and vehicle combination is not eligible for this era")]
    UnsupportedCombination,
    #[error("the era is closed to new submissions")]
    EraClosed,
    #[error("the era no longer accepts the replay version")]
    WrongEra,
    #[error("the player is no longer permitted to upload")]
    UploadsBanned,
    #[error(transparent)]
    Database(#[from] sea_orm::DbErr),
}

#[derive(Debug, thiserror::Error)]
pub enum TestValidationError {
    #[error("The hotlap's combination is not eligible for this era")]
    UnsupportedCombination,
    #[error(transparent)]
    Database(#[from] DbErr),
}

impl Hotlap {
    /// Makes a newly valid hotlap its chart's personal best when it beats the
    /// current row. The full comparator is deliberately shared with rebuilds.
    pub async fn consider_personal_best<C>(&self, database: &C) -> Result<(), DbErr>
    where
        C: ConnectionTrait,
    {
        let hotlap_id = self.id;
        // The caller holds the catalogue admission lock and uses a transaction.
        // Lock before the upsert, so the following rerank sees prior chart writes.
        let chart = crate::models::chart::Entity::find_by_id(self.chart_id)
            .one(database)
            .await?
            .ok_or_else(|| DbErr::RecordNotFound("hotlap chart missing".into()))?;
        let era_id = chart.era_id;
        chart.lock(database).await?;
        let changed = database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                r"
INSERT INTO hotlap_personal_best (chart_id, player_id, hotlap_id)
SELECT chart_id, player_id, id
FROM hotlap
WHERE id = $1
  AND state = 'valid'
ON CONFLICT (chart_id, player_id) DO UPDATE
SET hotlap_id = EXCLUDED.hotlap_id
WHERE (
    SELECT ROW(lap_time_ms, created_at, id)
    FROM hotlap
    WHERE id = EXCLUDED.hotlap_id
) < (
    SELECT ROW(lap_time_ms, created_at, id)
    FROM hotlap
    WHERE id = hotlap_personal_best.hotlap_id
)
",
                [Value::from(hotlap_id)],
            ))
            .await?
            .rows_affected();
        if changed > 0 {
            chart.rerank_personal_bests(database).await?;
        }
        // Even a slower published lap changes the "exactly one hotlap" badge.
        crate::services::rebuild_badges::RebuildEraBadges::enqueue(database, era_id)
            .await
            .map_err(|error| DbErr::Custom(error.to_string()))?;
        Ok(())
    }

    /// Rebuilds a player's one chart after its present best was removed.
    /// The caller holds the chart lock from before removal through commit.
    pub async fn refresh_personal_best<C>(&self, database: &C) -> Result<(), DbErr>
    where
        C: ConnectionTrait,
    {
        let era_id = self.era_id;
        let player_id = self.player_id;
        let chart = crate::models::chart::Entity::find_by_id(self.chart_id)
            .one(database)
            .await?
            .ok_or_else(|| DbErr::RecordNotFound("hotlap chart missing".into()))?;
        let values = [Value::from(self.chart_id), Value::from(player_id)];
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                r"
DELETE FROM hotlap_personal_best
WHERE chart_id = $1 AND player_id = $2
",
                values.clone(),
            ))
            .await?;
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                r"
INSERT INTO hotlap_personal_best (chart_id, player_id, hotlap_id)
SELECT chart_id, player_id, id
FROM hotlap
WHERE chart_id = $1 AND player_id = $2
  AND state = 'valid'
ORDER BY lap_time_ms, created_at, id
LIMIT 1
",
                values,
            ))
            .await?;
        chart.rerank_personal_bests(database).await?;
        crate::services::rebuild_badges::RebuildEraBadges::enqueue(database, era_id)
            .await
            .map_err(|error| DbErr::Custom(error.to_string()))?;
        Ok(())
    }

    pub async fn insert(
        database: &(impl ConnectionTrait + TransactionTrait<Transaction = sea_orm::DatabaseTransaction>),
        new: NewHotlap<'_>,
        max_outstanding: u64,
    ) -> Result<Hotlap, InsertError> {
        let transaction = database.begin().await?;
        lfsplanet_core::db::lock_catalogue_read(&transaction).await?;
        let chart = crate::models::Chart::find_combination(
            &transaction,
            new.era_id,
            &new.track.to_string(),
            &new.vehicle.to_string(),
        )
        .await?
        .ok_or(InsertError::UnsupportedCombination)?;
        let active = HotlapMutation {
            chart_id: Set(chart.id),
            id: NotSet,
            player_id: Set(new.player_id),
            era_id: Set(new.era_id),
            track: Set(TrackId(new.track)),
            vehicle: Set(VehicleId(new.vehicle)),
            raw_vehicle_name: Set(new.raw_vehicle_name.to_owned()),
            mod_version: Set(new
                .mod_version
                .map(i16::try_from)
                .transpose()
                .map_err(|_| sea_orm::DbErr::Type("mod version exceeds SMALLINT".to_owned()))?),
            lap_time_ms: Set(Milliseconds::try_from(new.lap_time).map_err(|_| {
                sea_orm::DbErr::Type("duration exceeds BIGINT milliseconds".to_owned())
            })?),
            split_1_ms: Set(Milliseconds::try_from(new.split_times[0]).map_err(|_| {
                sea_orm::DbErr::Type("duration exceeds BIGINT milliseconds".to_owned())
            })?),
            split_2_ms: Set(Milliseconds::try_from(new.split_times[1]).map_err(|_| {
                sea_orm::DbErr::Type("duration exceeds BIGINT milliseconds".to_owned())
            })?),
            split_3_ms: Set(Milliseconds::try_from(new.split_times[2]).map_err(|_| {
                sea_orm::DbErr::Type("duration exceeds BIGINT milliseconds".to_owned())
            })?),
            split_4_ms: Set(Milliseconds::try_from(new.split_times[3]).map_err(|_| {
                sea_orm::DbErr::Type("duration exceeds BIGINT milliseconds".to_owned())
            })?),
            spr_attachment_id: Set(Some(new.spr_attachment_id)),
            source: Set(SOURCE_UPLOAD.to_owned()),
            fingerprint: Set(new.fingerprint.to_owned()),
            // Materialised from the same bits the row stores, purely so the chart
            // query can filter on it without decoding flags in SQL.
            steering: Set(SteeringInput::from_player_flags(
                PlayerFlags::from_bits_retain(new.player_flags),
            )),
            abs_enabled: Set(new.abs_enabled),
            player_flags: Set(PlayerFlagsBits(PlayerFlags::from_bits_retain(
                new.player_flags,
            ))),
            wind: Set(new.wind),
            added_mass: Set(new.added_mass),
            intake_restriction: Set(new.intake_restriction),
            created_at: NotSet,
            game_version: Set(GameVersionCode(new.game_version.clone())),
            state: Set(HotlapState::Pending),
            hlvc_result_code: Set(None),
            error_detail: Set(None),
            finished_at: Set(None),
        };

        // Locking the player serializes admission for that player. The repeated
        // in-transaction count is the authoritative queue-limit check.
        let admitted = match era_for(&transaction, new.era_id).await? {
            Some(era) => {
                if !era.is_open() {
                    return Err(InsertError::EraClosed);
                }
                if !era.accepts_replay_version(new.game_version) {
                    return Err(InsertError::WrongEra);
                }
                chart.is_available(&transaction).await?
            }
            None => false,
        };
        if !admitted {
            return Err(InsertError::UnsupportedCombination);
        }
        let player = PlayerEntity::find_by_id(new.player_id)
            .lock_exclusive()
            .one(&transaction)
            .await?
            .ok_or_else(|| {
                sea_orm::DbErr::RecordNotFound(format!(
                    "player {} disappeared while admitting a hotlap",
                    new.player_id
                ))
            })?;
        if player.deny_auth || player.deny_uploads {
            return Err(InsertError::UploadsBanned);
        }
        let outstanding = Self::count_outstanding(&transaction, new.player_id).await?;
        if outstanding >= max_outstanding {
            transaction.rollback().await?;
            return Err(InsertError::QueueFull {
                outstanding,
                limit: max_outstanding,
            });
        }

        let result = HotlapEntity::insert(active)
            .on_conflict_do_nothing_on([HotlapColumn::Source, HotlapColumn::Fingerprint])
            .exec_with_returning(&transaction)
            .await?;
        let model = match result {
            TryInsertResult::Inserted(model) => model,
            TryInsertResult::Conflicted => {
                transaction.rollback().await?;
                return Err(InsertError::Duplicate);
            }
            TryInsertResult::Empty => {
                transaction.rollback().await?;
                return Err(InsertError::Database(sea_orm::DbErr::Type(
                    "the hotlap insert produced no rows".to_owned(),
                )));
            }
        };
        crate::services::validate_hotlap::ValidateHotlap::enqueue(&transaction, model.id)
            .await
            .map_err(|error| sea_orm::DbErr::Custom(error.to_string()))?;
        transaction.commit().await?;
        Ok(model)
    }

    pub async fn count_outstanding<C>(database: &C, player_id: i64) -> Result<u64, sea_orm::DbErr>
    where
        C: ConnectionTrait,
    {
        HotlapEntity::find()
            .uploads()
            .owned_by(player_id)
            .outstanding()
            .count(database)
            .await
    }

    pub async fn delete_owned(
        database: &DatabaseConnection,
        hotlap_id: i64,
        player_id: i64,
    ) -> Result<Option<(i64, bool)>, sea_orm::DbErr> {
        Self::delete_matching(database, hotlap_id, Some(player_id)).await
    }

    /// Operator deletion, including imported hotlaps.
    pub async fn delete_by_id(
        database: &DatabaseConnection,
        hotlap_id: i64,
    ) -> Result<Option<(i64, bool)>, sea_orm::DbErr> {
        Self::delete_matching(database, hotlap_id, None).await
    }

    async fn delete_matching(
        database: &DatabaseConnection,
        hotlap_id: i64,
        owner: Option<i64>,
    ) -> Result<Option<(i64, bool)>, sea_orm::DbErr> {
        let transaction = database.begin().await?;
        lfsplanet_core::db::lock_catalogue_read(&transaction).await?;
        let mut query = HotlapEntity::find_by_id(hotlap_id);
        if let Some(player_id) = owner {
            query = query.uploads().owned_by(player_id);
        }
        let Some(hotlap) = query.lock_exclusive().one(&transaction).await? else {
            transaction.rollback().await?;
            return Ok(None);
        };
        let published = hotlap.state == HotlapState::Valid;
        let era_id = hotlap.era_id;
        if published {
            let chart = crate::models::chart::Entity::find_by_id(hotlap.chart_id)
                .one(&transaction)
                .await?
                .ok_or_else(|| DbErr::RecordNotFound("hotlap chart missing".into()))?;
            chart.lock(&transaction).await?;
        }
        HotlapEntity::delete_by_id(hotlap_id)
            .exec(&transaction)
            .await?;
        if published {
            // The foreign key removes the old projection row. Select the next best
            // lap before committing so no reader can observe a missing PB.
            hotlap.refresh_personal_best(&transaction).await?;
        }
        transaction.commit().await?;
        Ok(Some((era_id, published)))
    }

    pub async fn validate_owned_for_testing(
        database: &DatabaseConnection,
        hotlap_id: i64,
        player_id: i64,
    ) -> Result<Option<(Hotlap, Era)>, TestValidationError> {
        let transaction = database.begin().await?;
        lfsplanet_core::db::lock_catalogue_read(&transaction).await?;
        let Some(model) = HotlapEntity::find_by_id(hotlap_id)
            .uploads()
            .owned_by(player_id)
            .lock_exclusive()
            .one(&transaction)
            .await?
        else {
            transaction.rollback().await?;
            return Ok(None);
        };

        // The chart FK guarantees catalogue membership and matching codes.
        // Vehicle availability remains a mutable admission policy.
        let available = model
            .find_related(lfsplanet_core::models::vehicle::Entity)
            .filter(lfsplanet_core::models::vehicle::Column::Available.eq(true))
            .one(&transaction)
            .await?
            .is_some();
        if !available {
            transaction.rollback().await?;
            return Err(TestValidationError::UnsupportedCombination);
        }
        let era = model
            .find_related(EraEntity)
            .one(&transaction)
            .await?
            .ok_or_else(|| DbErr::RecordNotFound("hotlap era missing".into()))?;

        let mut active: HotlapMutation = model.into();
        active.state = Set(HotlapState::Valid);
        active.hlvc_result_code = Set(Some(1));
        active.error_detail = Set(None);
        active.finished_at = Set(Some(time::OffsetDateTime::now_utc()));
        let model = active.update(&transaction).await?;
        model.consider_personal_best(&transaction).await?;
        transaction.commit().await?;
        Ok(Some((model, era)))
    }
}

/// Loads the era a stored hotlap names, for an eligibility check.
async fn era_for<C>(database: &C, era_id: i64) -> Result<Option<Era>, sea_orm::DbErr>
where
    C: ConnectionTrait,
{
    EraEntity::find_by_id(era_id).one(database).await
}
