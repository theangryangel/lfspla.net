//! Captures LFS `Saved MP replay - <key>` system `IS_MSO` messages so completed
//! races can enqueue [`lfsplanet_zinc::MirrorZincReplay`] jobs.

use insim::{
    core::track::Track,
    identifiers::ConnectionId,
    insim::{Mso, MsoUserType},
};
use time::OffsetDateTime;

const SAVED_PREFIX: &str = "Saved MP replay - ";
const MAX_KEY_LEN: usize = 128;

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
}
