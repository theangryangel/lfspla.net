//! Shared vehicle, handicap, and tyre enforcement for ZINC and special events.
//!
//! Tracks each on-track player's latest `Npl` setup (updated on `Pit` tyre
//! changes and cleared on `PlayerLeft`), answers join requests (`Jrr`) against
//! the active [`ZincComboMeta`], and `/spec`s players whose tyres violate the
//! venue's rules.

use std::collections::HashMap;

use insim::{
    core::vehicle::Vehicle,
    identifiers::{ConnectionId, PlayerId, RequestId},
    insim::{Jrr, JrrAction, JrrStartPosition, Mst, Npl, Pit, PlayerType, TyreCompound},
};
use insim_extra::{
    director::Handicap,
    kitcar::{Context, Effects},
    world::{ConnectionInfo, World},
};

use super::{rotation::ZincComboMeta, zinc::driver::format_handicap};
use lfsplanet_zinc::tyres::TyreChoices;

/// Build a `/spec` command for `ucid` (or `/spec <pname>` for an AI driver).
pub(crate) fn spec_packet(
    world: &World,
    ucid: ConnectionId,
    ptype: PlayerType,
    pname: &str,
) -> Option<Mst> {
    if ptype.contains(PlayerType::AI) {
        Some(Mst::new(format!("/spec {pname}")))
    } else {
        world.connection(ucid).map(ConnectionInfo::spec)
    }
}

/// Build an `IS_JRR` reply for `ucid`.
pub(crate) fn jrr_reply(ucid: ConnectionId, jrraction: JrrAction) -> Jrr {
    Jrr {
        reqi: RequestId(0),
        plid: PlayerId(0),
        ucid,
        jrraction,
        startpos: JrrStartPosition::DefaultStartPosition,
    }
}

/// Reject a join request and tell `ucid` why.
pub(crate) fn reject_join<M: Send + 'static>(
    ucid: ConnectionId,
    why: impl Into<String>,
) -> Effects<M> {
    Effects::new()
        .packet(jrr_reply(ucid, JrrAction::Reject))
        .message(why, ucid)
}

/// Tracks active player setups and enforces vehicle, handicap, and tyre rules.
#[derive(Debug, Default)]
pub(crate) struct VehicleGuard {
    setups: HashMap<PlayerId, Npl>,
}

impl VehicleGuard {
    /// Handicap recorded for `plid` when they took the track, if known.
    pub(crate) fn handicap(&self, plid: PlayerId) -> Option<Handicap> {
        self.setups
            .get(&plid)
            .map(|setup| Handicap::new(setup.h_mass, setup.h_tres))
    }

    #[cfg(test)]
    pub(crate) fn setups(&self) -> &HashMap<PlayerId, Npl> {
        &self.setups
    }

    /// Record an on-track player's `Npl` snapshot and enforce tyres if `meta` is known.
    pub(crate) fn observe_setup<M: Send + 'static>(
        &mut self,
        npl: &Npl,
        meta: Option<&ZincComboMeta>,
        cx: &Context<'_>,
    ) -> Effects<M> {
        let _ = self.setups.insert(npl.plid, npl.clone());
        match meta {
            Some(meta) => Self::enforce_tyres(npl, meta, cx),
            None => Effects::none(),
        }
    }

    /// Re-check tyres for every tracked player still on track.
    pub(crate) fn recheck_tyres<M: Send + 'static>(
        &self,
        meta: Option<&ZincComboMeta>,
        cx: &Context<'_>,
    ) -> Effects<M> {
        let Some(meta) = meta else {
            return Effects::none();
        };
        self.setups
            .values()
            .filter(|npl| cx.world().player(npl.plid).is_some())
            .fold(Effects::none(), |effects, npl| {
                effects.and(Self::enforce_tyres(npl, meta, cx))
            })
    }

    /// Update tracked tyres after a pit stop and `/spec` if the new compounds are disallowed.
    pub(crate) fn on_pit<M: Send + 'static>(
        &mut self,
        pit: &Pit,
        meta: Option<&ZincComboMeta>,
        cx: &Context<'_>,
    ) -> Effects<M> {
        {
            let Some(npl) = self.setups.get_mut(&pit.plid) else {
                return Effects::none();
            };
            for (current, changed) in npl.tyres.iter_mut().zip(&pit.tyres) {
                if *changed != TyreCompound::NoChange {
                    *current = changed.clone();
                }
            }
        }
        let Some(meta) = meta else {
            return Effects::none();
        };
        self.setups
            .get(&pit.plid)
            .map_or_else(Effects::none, |npl| Self::enforce_tyres(npl, meta, cx))
    }

    /// Remove a player's tracked setup when they leave the track.
    pub(crate) fn on_player_left(&mut self, plid: PlayerId) {
        let _ = self.setups.remove(&plid);
    }

    /// Validate a join request (`npl.nump == 0`) against `meta`, returning either
    /// `JrrAction::Spawn` or `JrrAction::Reject` with an explanatory chat message.
    pub(crate) fn check_join<M: Send + 'static>(
        npl: &Npl,
        meta: &ZincComboMeta,
        cx: &Context<'_>,
    ) -> Effects<M> {
        let handicap = Handicap::new(npl.h_mass, npl.h_tres);
        let refuse = |why: String| {
            let uname = cx
                .world()
                .connection(npl.ucid)
                .map_or_default(|conn| conn.uname.as_str());
            tracing::info!(uname, car = %npl.cname, %why, "join refused");
            reject_join(npl.ucid, why)
        };
        if let Some(why) = venue_setup_hint(npl.cname, handicap, meta) {
            return refuse(why);
        }
        if let Some(why) = tyre_violation(npl.cname, handicap, &npl.tyres, meta) {
            return refuse(why);
        }
        Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Spawn))
    }

    fn enforce_tyres<M: Send + 'static>(
        npl: &Npl,
        meta: &ZincComboMeta,
        cx: &Context<'_>,
    ) -> Effects<M> {
        // A driver swap may have changed the connection since the NPL snapshot.
        let ucid = cx
            .world()
            .player(npl.plid)
            .map_or(npl.ucid, |player| player.ucid);
        let Some(conn) = cx.world().connection(ucid) else {
            return Effects::none();
        };
        let Some(why) = tyre_violation(
            npl.cname,
            Handicap::new(npl.h_mass, npl.h_tres),
            &npl.tyres,
            meta,
        ) else {
            return Effects::none();
        };
        let Some(spec) = spec_packet(cx.world(), conn.ucid, npl.ptype, &npl.pname) else {
            return Effects::none();
        };
        Effects::new().packet(spec).message(why, conn.ucid)
    }
}

fn venue_setup_hint(car: Vehicle, handicap: Handicap, meta: &ZincComboMeta) -> Option<String> {
    if meta.resolve_entry(car, Some(handicap)).is_some() {
        return None;
    }
    let variants: Vec<_> = meta
        .entries
        .iter()
        .filter(|entry| entry.vehicle == car)
        .map(|entry| entry.handicap)
        .collect();
    if variants.is_empty() {
        return Some(format!(
            "^1{car} is not allowed on this venue. Type ^3!cars ^1for allowed cars."
        ));
    }
    Some(setup_rejection(car, handicap, &variants))
}

fn setup_rejection(car: Vehicle, actual: Handicap, variants: &[Handicap]) -> String {
    let actual = format_handicap(actual).unwrap_or_else(|| "unrestricted".into());
    let mut lines = vec![
        format!("^1{car}: setup does not meet the requirements for this venue"),
        format!("^7Your setup: ^3{actual}"),
    ];
    for (index, &required) in variants.iter().enumerate() {
        let label = format_handicap(required).map_or_else(
            || "unrestricted".into(),
            |label| format!("at least {label}"),
        );
        let prefix = if index == 0 { "Required" } else { "Or" };
        lines.push(format!("^7{prefix}: ^3{label}"));
    }
    lines.push("^8Set restrictions in the garage. Type ^3!cars ^8for variant details.".into());
    lines.join("\n")
}

fn tyre_violation(
    car: Vehicle,
    handicap: Handicap,
    tyres: &[TyreCompound; 4],
    meta: &ZincComboMeta,
) -> Option<String> {
    let entry = meta.resolve_entry(car, Some(handicap))?;
    let allowed = &entry.tyres;
    if allowed.allows(tyres) {
        return None;
    }
    let mut actual = TyreChoices(tyres.to_vec()).names();
    actual.sort_unstable();
    actual.dedup();
    Some(format!(
        "^1{car} allows tyres: ^3{}\n^7Your tyres: ^3{} ^8(change in garage; see !cars)",
        allowed.names().join(", "),
        actual.join(", ")
    ))
}
