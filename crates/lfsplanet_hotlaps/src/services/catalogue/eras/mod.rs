//! Apply reviewed era catalogue changes within one locked transaction.

use crate::era_slug::EraSlug;
use crate::models::{
    Era,
    era::{
        ActiveModel as EraMutation, Column as EraColumn, Entity as EraEntity,
        definition::{EraDefinition, combination_keys},
    },
    ranking::{ActiveModel as RankingMutation, Column as RankingColumn, Entity as RankingEntity},
    ranking_chart_membership::{ActiveModel as MembershipMutation, Entity as MembershipEntity},
};
use anyhow::{Context, ensure};
use lfsplanet_core::db;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, DbBackend, EntityTrait, IntoActiveModel, QueryFilter, Set, Statement,
    TransactionTrait,
};
use std::collections::HashMap;
pub struct AffectedHotlaps {
    pub track: String,
    pub vehicle: String,
    pub state: String,
    pub laps: i64,
}
pub struct EraChange {
    pub existing: Option<EraDefinition>,
    pub desired: EraDefinition,
    pub affected: Vec<AffectedHotlaps>,
}

pub async fn delete(database: &DatabaseConnection, id: &EraSlug) -> anyhow::Result<()> {
    let transaction = database.begin().await?;
    db::lock_catalogue_write(&transaction).await?;
    let result = EraEntity::delete_many()
        .filter(EraColumn::Slug.eq(id.clone()))
        .exec(&transaction)
        .await?;
    ensure!(result.rows_affected == 1, "era {id:?} was not found");
    crate::models::Era::validate_version_requirements(&transaction)
        .await
        .context("deleting the era would make the catalogue invalid")?;
    transaction
        .commit()
        .await
        .context("failed to delete era; stored hotlaps may still reference it")?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub(super) async fn persist(
    transaction: &DatabaseTransaction,
    existing: Option<Era>,
    desired: &EraDefinition,
) -> anyhow::Result<()> {
    let version_requirement = desired.version_requirement.clone();
    let description = desired
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let era = if let Some(existing) = existing {
        let mut active = existing.into_active_model();
        active.title = Set(desired.title.trim().to_owned());
        active.description = Set(description);
        active.installation_id = Set(desired.installation_id.clone());
        active.version_requirement = Set(version_requirement);
        active.opens_at = Set(desired.opens_at);
        active.closes_at = Set(desired.closes_at);
        active.update(transaction).await?
    } else {
        EraMutation {
            id: NotSet,
            slug: Set(desired.id.clone()),
            title: Set(desired.title.trim().to_owned()),
            description: Set(description),
            installation_id: Set(desired.installation_id.clone()),
            version_requirement: Set(version_requirement),
            opens_at: Set(desired.opens_at),
            closes_at: Set(desired.closes_at),
        }
        .insert(transaction)
        .await?
    };

    let mut chart_ids = HashMap::new();
    for (track, vehicle) in combination_keys(desired) {
        let row = transaction
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO chart (era_id, track_id, vehicle_id) VALUES ($1, $2, $3)
             ON CONFLICT (era_id, track_id, vehicle_id) DO UPDATE SET era_id = EXCLUDED.era_id
             RETURNING id",
                [era.id.into(), track.clone().into(), vehicle.clone().into()],
            ))
            .await?
            .context("chart upsert returned no ID")?;
        chart_ids.insert((track, vehicle), row.try_get::<i64>("", "id")?);
    }

    let existing_rankings = RankingEntity::find()
        .filter(RankingColumn::EraId.eq(era.id))
        .all(transaction)
        .await?
        .into_iter()
        .map(|ranking| (ranking.slug.clone(), ranking))
        .collect::<HashMap<_, _>>();
    for (position, definition) in desired.rankings.iter().enumerate() {
        let position = i32::try_from(position).context("too many rankings for one era")?;
        let badge = definition
            .badge
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .context("failed to serialize ranking badge")?;
        let ranking = if let Some(existing) = existing_rankings.get(&definition.id) {
            let mut active = existing.clone().into_active_model();
            active.position = Set(position);
            active.title = Set(definition.title.trim().to_owned());
            active.description = Set(definition.description.trim().to_owned());
            active.benchmark_percent = Set(definition.rules.benchmark_percent);
            active.nation_max_points = Set(definition.rules.nation_max_points);
            active.nation_driver_limit = Set(definition.rules.nation_driver_limit);
            active.badge = Set(badge);
            active.update(transaction).await?
        } else {
            RankingMutation {
                id: NotSet,
                era_id: Set(era.id),
                slug: Set(definition.id.clone()),
                position: Set(position),
                title: Set(definition.title.trim().to_owned()),
                description: Set(definition.description.trim().to_owned()),
                benchmark_percent: Set(definition.rules.benchmark_percent),
                nation_max_points: Set(definition.rules.nation_max_points),
                nation_driver_limit: Set(definition.rules.nation_driver_limit),
                badge: Set(badge),
            }
            .insert(transaction)
            .await?
        };

        MembershipEntity::delete_many()
            .filter(crate::models::ranking_chart_membership::Column::RankingId.eq(ranking.id))
            .exec(transaction)
            .await?;

        let charts = definition
            .combinations
            .pairs()
            .enumerate()
            .map(|(chart_position, chart)| {
                Ok(MembershipMutation {
                    era_id: Set(era.id),
                    ranking_id: Set(ranking.id),
                    position: Set(
                        i32::try_from(chart_position).context("too many charts for one ranking")?
                    ),
                    chart_id: Set(chart_ids[&(chart.track.to_string(), chart.vehicle.to_string())]),
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        MembershipEntity::insert_many(charts)
            .exec(transaction)
            .await?;
    }
    let desired_slugs = desired
        .rankings
        .iter()
        .map(|ranking| ranking.id.to_string())
        .collect::<Vec<_>>();
    RankingEntity::delete_many()
        .filter(RankingColumn::EraId.eq(era.id))
        .filter(RankingColumn::Slug.is_not_in(desired_slugs))
        .exec(transaction)
        .await?;
    // Defer pruning until every ranking membership and standalone chart has
    // been reconciled, so existing charts retain their IDs and laps when moved
    // between rankings and standalone era charts.
    let kept_chart_ids: Vec<i64> = chart_ids.values().copied().collect();
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM chart WHERE era_id = $1 AND NOT (id = ANY($2::bigint[]))",
            [era.id.into(), kept_chart_ids.into()],
        ))
        .await?;
    Ok(())
}

pub(super) async fn affected_hotlaps<C: ConnectionTrait>(
    database: &C,
    era_id: i64,
    desired: &EraDefinition,
) -> anyhow::Result<Vec<AffectedHotlaps>> {
    let pairs: Vec<_> = combination_keys(desired)
        .into_iter()
        .map(|(track, vehicle)| serde_json::json!({"track": track, "vehicle": vehicle}))
        .collect();
    let rows = database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT track, vehicle, state, COUNT(*)::BIGINT AS laps
         FROM hotlap
         WHERE era_id = $1 AND vehicle IS NOT NULL
           AND NOT EXISTS (
             SELECT 1 FROM jsonb_to_recordset($2::jsonb) AS pair(track TEXT, vehicle TEXT)
             WHERE pair.track = hotlap.track AND pair.vehicle = hotlap.vehicle)
         GROUP BY track, vehicle, state ORDER BY track, vehicle, state",
            [era_id.into(), serde_json::json!(pairs).into()],
        ))
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(AffectedHotlaps {
                track: row.try_get("", "track")?,
                vehicle: row.try_get("", "vehicle")?,
                state: row.try_get("", "state")?,
                laps: row.try_get("", "laps")?,
            })
        })
        .collect()
}

/// Check ranking references before committing an era, even if it has no players.
pub(super) async fn validate_ranking_references(
    transaction: &DatabaseTransaction,
) -> anyhow::Result<()> {
    use crate::models::ranking::{self, RankingBadgeDefinition};
    if let Some(row) = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT era.slug AS era_slug, ranking.slug, chart.track_id
             FROM ranking_chart_membership membership
             JOIN ranking ON ranking.id = membership.ranking_id
             JOIN era ON era.id = ranking.era_id
             JOIN chart ON chart.id = membership.chart_id
             JOIN track ON track.id = chart.track_id
             WHERE track.is_drag
             LIMIT 1",
        ))
        .await?
    {
        let era_slug: String = row.try_get("", "era_slug")?;
        let slug: String = row.try_get("", "slug")?;
        let track: String = row.try_get("", "track_id")?;
        anyhow::bail!(
            "ranking {era_slug}/{slug} includes drag track {track}; define drag combinations under era charts instead"
        );
    }
    for ranking in ranking::Entity::find().all(transaction).await? {
        let Some(value) = ranking.badge else { continue };
        let badge: RankingBadgeDefinition = serde_json::from_value(value)?;
        for variant_id in ["standard", "gold", "silver", "bronze"] {
            ensure!(
                lfsplanet_core::models::badge::variant::Entity::find_by_id((
                    badge.id.to_string(),
                    variant_id.to_owned()
                ))
                .one(transaction)
                .await?
                .is_some(),
                "ranking {} references missing badge variant {}/{}",
                ranking.slug,
                badge.id,
                variant_id
            );
        }
        if let Some(completion) = badge.completion {
            ensure!(
                lfsplanet_core::models::badge::variant::Entity::find_by_id((
                    completion.id.to_string(),
                    "standard".to_owned()
                ))
                .one(transaction)
                .await?
                .is_some(),
                "ranking {} references missing completion badge {}",
                ranking.slug,
                completion.id
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
