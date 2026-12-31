//! Synthetic demo era, rankings, charts, and hotlaps for development databases.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use anyhow::{Context, ensure};
use lfsplanet_core::{demo::DemoPlayer, milliseconds::Milliseconds};
use rand::{RngExt, seq::SliceRandom};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::models::Era;

const BATCH_SIZE: usize = 500;

/// A demo player's identifying fields as stored for existing demo hotlaps.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoPlayerIdentity {
    pub username: String,
    pub display_name: String,
}

/// Demo hotlaps written inside a transaction, with post-commit badge rebuilding pending.
pub struct PendingDemo {
    era: Era,
    pub hotlaps: usize,
}

impl PendingDemo {
    /// Rebuilds badges for the demo era. Call after the transaction commits.
    pub async fn finish(self, database: &DatabaseConnection) -> anyhow::Result<usize> {
        progress(
            "Rebuilding badges (demo data is committed)",
            self.era.rebuild_badges(database),
        )
        .await
        .context("demo data was committed, but badge rebuilding failed")?;
        Ok(self.hotlaps)
    }
}

/// Logs periodic progress while awaiting a long-running demo operation.
pub async fn progress<T, E>(label: &str, task: impl Future<Output = Result<T, E>>) -> Result<T, E> {
    let started = Instant::now();
    tracing::info!("{label}...");
    let mut interval = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(5),
        Duration::from_secs(5),
    );
    tokio::pin!(task);
    loop {
        tokio::select! {
            result = &mut task => {
                let status = if result.is_ok() { "finished" } else { "failed" };
                tracing::info!("{label}: {status} after {:.1}s.", started.elapsed().as_secs_f64());
                return result;
            }
            _ = interval.tick() => {
                tracing::info!("{label}: still running ({:.0}s elapsed)...", started.elapsed().as_secs_f64());
            }
        }
    }
}

/// Creates the demo era/ranking/charts, inserts synthetic hotlaps for `players`,
/// and rebuilds personal bests inside `transaction`.
#[allow(clippy::too_many_lines)]
pub async fn populate_in(
    transaction: &DatabaseTransaction,
    rng: &mut impl RngExt,
    players: &[DemoPlayer],
    coverage: u8,
    now: OffsetDateTime,
) -> anyhow::Result<PendingDemo> {
    let era = progress(
        "Creating the demo era and track/vehicle combinations",
        create_era(transaction),
    )
    .await?;
    let mut charts = era.combinations().all(transaction).await?;
    ensure!(!charts.is_empty(), "the demo catalogue has no combinations");
    charts.shuffle(rng);
    charts.truncate((charts.len() * usize::from(coverage)).div_ceil(100));
    tracing::info!(
        "Populating {} combinations with {} players ({coverage}% coverage, standard tracks and vehicles only).",
        charts.len(),
        players.len(),
    );
    let baselines: Vec<Milliseconds> = charts
        .iter()
        .map(|_| Milliseconds::from_millis(rng.random_range(40_000..200_000)))
        .collect();

    let mut total = 0;
    let mut pending = Vec::with_capacity(BATCH_SIZE);
    let started = Instant::now();
    let mut last_report = started;
    tracing::info!("Generating and inserting hotlaps...");
    for (index, player) in players.iter().enumerate() {
        for chart_index in entries(rng, player.activity, index, players.len(), charts.len()) {
            let chart = &charts[chart_index];
            let (lap_time, date) = lap(rng, player.pace, baselines[chart_index], now);
            pending.push(json!({
                "player": player.id,
                "era": era.id,
                "track": chart.track_id.to_string(),
                "vehicle": chart.vehicle_id.to_string(),
                "lap": lap_time,
                "date": date.unix_timestamp(),
                "version": "0.0A",
                "fingerprint": format!("demo:{}:{}:{}:{}", era.id, player.id, chart.track_id, chart.vehicle_id),
            }));
            if pending.len() == BATCH_SIZE {
                total += insert_hotlaps(transaction, &pending).await?;
                pending.clear();
                if last_report.elapsed() >= Duration::from_secs(2) {
                    tracing::info!(
                        "Hotlaps inserted: {total}; processing player {}/{}; elapsed {:.0}s",
                        index + 1,
                        players.len(),
                        started.elapsed().as_secs_f64()
                    );
                    last_report = Instant::now();
                }
            }
        }
    }
    if !pending.is_empty() {
        total += insert_hotlaps(transaction, &pending).await?;
        pending.clear();
    }
    // These uncommitted inserts are invisible to autovacuum.
    tracing::info!(
        "Inserted {total} hotlaps for {} players in {:.1}s.",
        players.len(),
        started.elapsed().as_secs_f64()
    );
    progress(
        "Updating database statistics",
        transaction.execute_raw(Statement::from_string(
            DbBackend::Postgres,
            "ANALYZE player, hotlap, chart, ranking_chart_membership".to_owned(),
        )),
    )
    .await?;
    progress(
        "Rebuilding personal bests and chart positions",
        era.rebuild_personal_bests(transaction),
    )
    .await?;
    progress(
        "Updating ranking statistics",
        transaction.execute_raw(Statement::from_string(
            DbBackend::Postgres,
            "ANALYZE hotlap_personal_best".to_owned(),
        )),
    )
    .await?;
    tracing::info!(
        era = %era.slug,
        combinations = charts.len(),
        hotlaps = total,
        "demo era generated"
    );
    Ok(PendingDemo {
        era,
        hotlaps: total,
    })
}

/// Returns players who already have at least one demo hotlap in the database.
pub async fn demo_players(
    database: &DatabaseConnection,
) -> anyhow::Result<Vec<DemoPlayerIdentity>> {
    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT lfs_username, display_name FROM player
             WHERE EXISTS (SELECT 1 FROM hotlap
                 WHERE hotlap.player_id = player.id AND hotlap.source = 'demo')
             ORDER BY id"
                .to_owned(),
        ))
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(DemoPlayerIdentity {
                username: row.try_get("", "lfs_username")?,
                display_name: row.try_get("", "display_name")?,
            })
        })
        .collect::<Result<Vec<_>, sea_orm::DbErr>>()
        .map_err(Into::into)
}

async fn create_era(database: &DatabaseTransaction) -> anyhow::Result<Era> {
    database
        .execute_raw(Statement::from_string(
            DbBackend::Postgres,
            "INSERT INTO era (slug, title, version_requirement, installation_id, opens_at, closes_at)
             VALUES ('demo', 'Demo', '=0.0A', 'demo', NULL, NULL)
             ON CONFLICT (slug) DO UPDATE SET
                title = EXCLUDED.title,
                version_requirement = EXCLUDED.version_requirement,
                installation_id = EXCLUDED.installation_id,
                opens_at = EXCLUDED.opens_at,
                closes_at = EXCLUDED.closes_at"
                .to_owned(),
        ))
        .await?;
    Era::validate_version_requirements(database).await?;
    let era = Era::find_by_slug(database, &"demo".parse().unwrap())
        .await?
        .context("demo era was not found")?;
    let ranking = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO ranking (era_id, slug, position, title, description,
                benchmark_percent, nation_max_points, nation_driver_limit, badge)
             VALUES ($1, 'all', 0, 'Demo ranking', 'Synthetic laps across standard tracks and vehicles.',
                103, 10, 3, '{\"id\":\"all\",\"qualification\":{\"type\":\"ranked\",\"limit\":3}}'::jsonb)
             ON CONFLICT (era_id, slug) DO UPDATE SET
                position = EXCLUDED.position,
                title = EXCLUDED.title,
                description = EXCLUDED.description,
                benchmark_percent = EXCLUDED.benchmark_percent,
                nation_max_points = EXCLUDED.nation_max_points,
                nation_driver_limit = EXCLUDED.nation_driver_limit,
                badge = EXCLUDED.badge
             RETURNING id",
            [era.id.into()],
        ))
        .await?
        .context("demo ranking upsert returned no ID")?;
    let ranking_id = ranking.try_get::<i64>("", "id")?;
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO chart (era_id, track_id, vehicle_id)
             SELECT $1, track.id, vehicle.id FROM track CROSS JOIN vehicle
             WHERE NOT track.open_configuration AND vehicle.available AND vehicle.kind = 'standard'
             ON CONFLICT (era_id, track_id, vehicle_id) DO NOTHING",
            [era.id.into()],
        ))
        .await?;
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM ranking_chart_membership WHERE era_id = $1 AND ranking_id = $2",
            [era.id.into(), ranking_id.into()],
        ))
        .await?;
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO ranking_chart_membership (era_id, ranking_id, position, chart_id)
             SELECT ranking.era_id, ranking.id,
                (row_number() OVER (PARTITION BY ranking.id ORDER BY chart.track_id, chart.vehicle_id) - 1)::integer, chart.id
             FROM ranking
             JOIN chart ON chart.era_id = ranking.era_id
             JOIN track ON track.id = chart.track_id
             WHERE ranking.era_id = $1 AND NOT track.is_drag",
            [era.id.into()],
        ))
        .await?;
    Ok(era)
}

async fn insert_hotlaps(database: &impl ConnectionTrait, rows: &[Value]) -> anyhow::Result<usize> {
    let result = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO hotlap (
                player_id, era_id, chart_id, track, vehicle, raw_vehicle_name,
                lap_time_ms, split_1_ms, split_2_ms, split_3_ms, split_4_ms,
                source, fingerprint, steering, player_flags, created_at, game_version, state
             ) SELECT player, era, chart.id, track, vehicle, vehicle,
                lap, lap / 3, lap * 2 / 3, lap, 0,
                'demo', fingerprint, 'wheel', 0, to_timestamp(date), version, 'valid'
             FROM jsonb_to_recordset($1) AS h(
                player BIGINT, era BIGINT, track TEXT, vehicle TEXT, lap BIGINT,
                fingerprint TEXT, date BIGINT, version TEXT
             ) JOIN chart ON chart.era_id = h.era AND chart.track_id = h.track AND chart.vehicle_id = h.vehicle
             ON CONFLICT (source, fingerprint) DO NOTHING",
            [json!(rows).into()],
        ))
        .await?;
    Ok(usize::try_from(result.rows_affected())?)
}

/// Give every selected chart a driver, then fill remaining entries by activity.
fn entries(
    rng: &mut impl RngExt,
    activity: u8,
    player: usize,
    players: usize,
    charts: usize,
) -> Vec<usize> {
    let target = match activity {
        0..=64 => rng.random_range(1..=5),
        65..=94 => rng.random_range(6..=60),
        _ => rng.random_range(charts.div_ceil(2)..=charts),
    }
    .min(charts);
    let mut selected: Vec<_> = (player..charts).step_by(players).collect();
    let mut remaining: Vec<_> = (0..charts)
        .filter(|index| index % players != player)
        .collect();
    remaining.shuffle(rng);
    selected.extend(
        remaining
            .into_iter()
            .take(target.saturating_sub(selected.len())),
    );
    selected.sort_unstable();
    selected
}

fn lap(
    rng: &mut impl RngExt,
    pace: i64,
    baseline: Milliseconds,
    now: OffsetDateTime,
) -> (Milliseconds, OffsetDateTime) {
    let milliseconds = baseline.as_millis() * (pace + rng.random_range(0..100)) / 1000;
    (
        Milliseconds::from_millis(milliseconds),
        now - time::Duration::seconds(rng.random_range(0..31_536_000)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};
    use std::collections::BTreeSet;

    #[test]
    fn entries_cover_every_chart_and_stay_sorted_unique() {
        let mut rng = StdRng::seed_from_u64(7);
        let players = 5;
        let charts = 23;
        let mut covered = BTreeSet::new();
        for player in 0..players {
            let chosen = entries(&mut rng, 10, player, players, charts);
            assert!(chosen.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(chosen.iter().all(|&index| index < charts));
            covered.extend(chosen);
        }
        assert_eq!(covered.len(), charts);
    }

    #[test]
    fn lap_respects_pace_and_year_window() {
        let mut rng = StdRng::seed_from_u64(9);
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(400);
        let baseline = Milliseconds::from_millis(100_000);
        for _ in 0..50 {
            let (time, at) = lap(&mut rng, 1100, baseline, now);
            assert!(time.as_millis() >= 110_000 && time.as_millis() < 120_000);
            assert!(at <= now && at > now - time::Duration::seconds(31_536_000));
        }
    }
}
