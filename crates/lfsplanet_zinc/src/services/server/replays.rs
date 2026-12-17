//! Captures LFS `Saved MP replay - <key>` system messages and mirrors the
//! published `.mpr` from the host into attachment storage.

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use futures::StreamExt;
use insim::{
    core::track::Track,
    identifiers::ConnectionId,
    insim::{Mso, MsoUserType},
};
use lfsplanet_core::models::attachment;
use object_store::ObjectStore;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use time::{OffsetDateTime, format_description::BorrowedFormatItem, macros::format_description};

const SAVED_PREFIX: &str = "Saved MP replay - ";
const MAX_KEY_LEN: usize = 128;
const MAX_REPLAY_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const INITIAL_DELAY: Duration = Duration::from_secs(15);
const RETRY_DELAYS: &[Duration] = &[
    Duration::from_secs(20),
    Duration::from_secs(40),
    Duration::from_secs(60),
];
const MINUTE_OFFSETS: &[i64] = &[0, 1, -1, 2];
const STAMP_FORMAT: &[BorrowedFormatItem<'_>] =
    format_description!("[year][month][day]_[hour][minute]");

/// A race replay announced by LFS via a system `IS_MSO` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedReplay {
    pub key: String,
    pub track: Track,
    pub observed_at: OffsetDateTime,
}

/// Parses a system `IS_MSO` message of the form `Saved MP replay - FE3_race_3L_1R_0F`.
///
/// Rejects player-sent messages (non-local `ucid` or non-`System` `usertype`),
/// non-race sessions (practice/qualifying), and unsafe characters.
pub fn parse_saved_replay(mso: &Mso, observed_at: OffsetDateTime) -> Option<SavedReplay> {
    if mso.ucid != ConnectionId::LOCAL || mso.usertype != MsoUserType::System {
        return None;
    }
    let key = mso.msg.trim().strip_prefix(SAVED_PREFIX)?.trim();
    if key.is_empty()
        || key.len() > MAX_KEY_LEN
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    let mut parts = key.split('_');
    let track: Track = parts.next()?.parse().ok()?;
    let session = parts.next()?;
    if !session.eq_ignore_ascii_case("race") {
        return None;
    }
    Some(SavedReplay {
        key: key.to_owned(),
        track,
        observed_at,
    })
}

/// Candidate `.mpr` filenames around `observed_at` (in UTC), ordered most likely first.
pub(crate) fn candidate_filenames(key: &str, observed_at: OffsetDateTime) -> Vec<String> {
    let utc = observed_at.to_offset(time::UtcOffset::UTC);
    MINUTE_OFFSETS
        .iter()
        .filter_map(|&offset| {
            let candidate = utc + time::Duration::minutes(offset);
            let stamp = candidate.format(STAMP_FORMAT).ok()?;
            Some(format!("{key}_{stamp}.mpr"))
        })
        .collect()
}

/// Probes the LFS host's static replay URL and mirrors matched `.mpr` files
/// into attachment storage.
#[derive(Clone)]
pub(crate) struct ReplayFetcher {
    database: DatabaseConnection,
    object_store: Arc<dyn ObjectStore>,
    base_url: String,
    client: reqwest::Client,
    initial_delay: Duration,
    retry_delays: Vec<Duration>,
}

impl std::fmt::Debug for ReplayFetcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplayFetcher")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl ReplayFetcher {
    pub(crate) fn new(
        database: DatabaseConnection,
        object_store: Arc<dyn ObjectStore>,
        base_url: &str,
    ) -> anyhow::Result<Self> {
        let trimmed = base_url.trim().trim_end_matches('/');
        anyhow::ensure!(!trimmed.is_empty(), "replay_base_url must not be empty");
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent("lfspla.net-zinc")
            .build()
            .context("failed to build replay HTTP client")?;
        Ok(Self {
            database,
            object_store,
            base_url: trimmed.to_owned(),
            client,
            initial_delay: INITIAL_DELAY,
            retry_delays: RETRY_DELAYS.to_vec(),
        })
    }

    /// Spawn a background task to probe, download, and attach the replay for `round_id`.
    pub(crate) fn spawn(&self, round_id: i64, replay: SavedReplay) {
        let fetcher = self.clone();
        drop(tokio::spawn(async move {
            if let Err(error) = fetcher.fetch_and_attach(round_id, &replay).await {
                tracing::warn!(
                    round = round_id,
                    key = %replay.key,
                    error = format!("{error:#}"),
                    "failed to mirror race replay"
                );
            }
        }));
    }

    async fn fetch_and_attach(&self, round_id: i64, replay: &SavedReplay) -> anyhow::Result<bool> {
        if !self.initial_delay.is_zero() {
            tokio::time::sleep(self.initial_delay).await;
        }
        let candidates = candidate_filenames(&replay.key, replay.observed_at);
        let attempts = self.retry_delays.len() + 1;
        for attempt in 0..attempts {
            if let Some((filename, bytes)) = self.probe_and_download(&candidates).await? {
                let size = bytes.len();
                let transaction = self.database.begin().await?;
                let stored = attachment::Model::store_with_filename(
                    &transaction,
                    self.object_store.as_ref(),
                    bytes,
                    "mpr",
                    "application/octet-stream",
                    Some(&filename),
                    Some(&filename),
                )
                .await?;
                let _ = transaction
                    .execute_raw(Statement::from_sql_and_values(
                        DbBackend::Postgres,
                        "UPDATE zinc_round
                         SET replay_attachment_id = $1
                         WHERE id = $2 AND replay_attachment_id IS NULL",
                        [stored.id.into(), round_id.into()],
                    ))
                    .await?;
                transaction.commit().await?;
                tracing::info!(
                    round = round_id,
                    %filename,
                    attachment_id = stored.id,
                    bytes = size,
                    "race replay mirrored"
                );
                return Ok(true);
            }
            if let Some(&delay) = self.retry_delays.get(attempt)
                && !delay.is_zero()
            {
                tokio::time::sleep(delay).await;
            }
        }
        tracing::warn!(
            round = round_id,
            key = %replay.key,
            "published race replay not found after probing"
        );
        Ok(false)
    }

    async fn probe_and_download(
        &self,
        candidates: &[String],
    ) -> anyhow::Result<Option<(String, Vec<u8>)>> {
        for filename in candidates {
            let url = format!("{}/{filename}", self.base_url);
            let head = match self.client.head(&url).send().await {
                Ok(response) => response,
                Err(error) => {
                    tracing::debug!(%url, %error, "replay HEAD probe failed");
                    continue;
                }
            };
            if !head.status().is_success() {
                continue;
            }
            if let Some(len) = head.content_length() {
                if len == 0 {
                    continue;
                }
                if usize::try_from(len).is_ok_and(|size| size > MAX_REPLAY_BYTES)
                    || usize::try_from(len).is_err()
                {
                    anyhow::bail!("replay {filename} exceeds maximum size ({len} bytes)");
                }
            }
            let response = self
                .client
                .get(&url)
                .send()
                .await
                .with_context(|| format!("failed to download replay {url}"))?;
            if !response.status().is_success() {
                continue;
            }
            let bytes = read_bounded(response, MAX_REPLAY_BYTES).await?;
            if bytes.is_empty() {
                continue;
            }
            return Ok(Some((filename.clone(), bytes)));
        }
        Ok(None)
    }
}

async fn read_bounded(response: reqwest::Response, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("failed reading replay response body")?;
        if out.len().saturating_add(chunk.len()) > max_bytes {
            anyhow::bail!("replay body exceeded {max_bytes} bytes");
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    fn sys_mso(msg: &str) -> Mso {
        Mso {
            ucid: ConnectionId::LOCAL,
            usertype: MsoUserType::System,
            msg: msg.into(),
            ..Default::default()
        }
    }

    #[test]
    fn parses_system_race_replay_mso() {
        let at = datetime!(2026-12-17 09:47:08 UTC);
        let parsed = parse_saved_replay(&sys_mso("Saved MP replay - BL1_race_3L_1R_0F"), at)
            .expect("should parse race replay");
        assert_eq!(parsed.key, "BL1_race_3L_1R_0F");
        assert_eq!(parsed.track, "BL1".parse().unwrap());
        assert_eq!(parsed.observed_at, at);

        let rev = parse_saved_replay(&sys_mso("Saved MP replay - FE3R_race_1H_12R_10F"), at)
            .expect("should parse reverse timed race");
        assert_eq!(rev.key, "FE3R_race_1H_12R_10F");
        assert_eq!(rev.track, "FE3R".parse().unwrap());
    }

    #[test]
    fn rejects_spoofed_non_race_and_unsafe_mso() {
        let at = datetime!(2026-12-17 09:47:08 UTC);
        // Player-sent message (non-zero ucid)
        assert!(
            parse_saved_replay(
                &Mso {
                    ucid: ConnectionId(5),
                    usertype: MsoUserType::System,
                    msg: "Saved MP replay - BL1_race_3L_1R_0F".into(),
                    ..Default::default()
                },
                at,
            )
            .is_none()
        );
        // User chat message on local ucid
        assert!(
            parse_saved_replay(
                &Mso {
                    ucid: ConnectionId::LOCAL,
                    usertype: MsoUserType::User,
                    msg: "Saved MP replay - BL1_race_3L_1R_0F".into(),
                    ..Default::default()
                },
                at,
            )
            .is_none()
        );
        // Non-race sessions
        assert!(parse_saved_replay(&sys_mso("Saved MP replay - BL1_qual_15M_4R"), at).is_none());
        assert!(parse_saved_replay(&sys_mso("Saved MP replay - BL1_prac_0L_1R"), at).is_none());
        // Path traversal / unsafe chars
        assert!(parse_saved_replay(&sys_mso("Saved MP replay - BL1_race_../secret"), at).is_none());
        assert!(parse_saved_replay(&sys_mso("Saved MP replay - BL1_race_a b"), at).is_none());
    }

    #[test]
    fn generates_minute_window_across_day_boundary() {
        let at = datetime!(2026-12-17 23:59:55 UTC);
        let names = candidate_filenames("FE3_race_3L_1R_0F", at);
        assert_eq!(
            names,
            vec![
                "FE3_race_3L_1R_0F_20261217_2359.mpr",
                "FE3_race_3L_1R_0F_20261218_0000.mpr",
                "FE3_race_3L_1R_0F_20261217_2358.mpr",
                "FE3_race_3L_1R_0F_20261218_0001.mpr",
            ]
        );
    }

    #[tokio::test]
    async fn probes_and_downloads_from_candidate_window() {
        use axum::{Router, routing::get};

        let expected = b"LFSMPR-test-bytes".to_vec();
        let body = expected.clone();
        // Serve only the +1 minute rollover filename to verify window probing.
        let app = Router::new().route(
            "/BL1_race_3L_1R_0F_20261217_0948.mpr",
            get(move || {
                let body = body.clone();
                async move { body }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let base_url = format!("http://{addr}");
        let client = reqwest::Client::new();
        let candidates =
            candidate_filenames("BL1_race_3L_1R_0F", datetime!(2026-12-17 09:47:58 UTC));
        let mut found = None;
        for filename in &candidates {
            let url = format!("{base_url}/{filename}");
            let head = client.head(&url).send().await.unwrap();
            if head.status().is_success() {
                let resp = client.get(&url).send().await.unwrap();
                let bytes = read_bounded(resp, MAX_REPLAY_BYTES).await.unwrap();
                found = Some((filename.clone(), bytes));
                break;
            }
        }
        server.abort();
        assert_eq!(
            found,
            Some(("BL1_race_3L_1R_0F_20261217_0948.mpr".to_owned(), expected))
        );
    }
}
