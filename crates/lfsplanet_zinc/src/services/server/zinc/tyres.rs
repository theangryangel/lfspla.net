//! Tyre checks on joins, observed cars, and pit changes.

use insim::{
    core::vehicle::Vehicle,
    insim::{Npl, Pit, TyreCompound},
};
use insim_extra::kitcar::{Context, Effects, director::Handicap};

use super::{Msg, Zinc, active_combo_meta, licence::Driver};
use crate::services::server::rotation::ZincComboMeta;

impl Zinc {
    pub(super) fn tyre_violation(
        &self,
        car: Vehicle,
        handicap: Handicap,
        tyres: &[TyreCompound; 4],
        driver: Option<Driver>,
        meta: Option<&ZincComboMeta>,
    ) -> Option<String> {
        let required = meta.map_or(handicap, |meta| meta.effective_handicap(car, handicap));
        if let Some(entry) = meta.and_then(|m| m.resolve_entry(car, Some(required)))
            && !entry.tyres.allows(tyres)
        {
            return Some(format!(
                "^1{car} allows tyres: ^3{}",
                entry.tyres.names().join(", ")
            ));
        }
        if let Some(driver) = driver {
            let entries: Vec<_> = driver
                .unlocked_entries(&self.ladder)
                .filter(|e| e.vehicle == car && e.satisfied_by(required))
                .collect();
            if !entries.is_empty() && !entries.iter().any(|e| e.tyres.allows(tyres)) {
                let mut names: Vec<_> = entries.iter().flat_map(|e| e.tyres.names()).collect();
                names.sort();
                names.dedup();
                return Some(format!(
                    "^1{car} allows tyres for your licence: ^3{}",
                    names.join(", ")
                ));
            }
        }
        None
    }

    fn enforce_tyres(&self, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
        // A driver swap may have changed the connection since the NPL snapshot.
        let ucid = cx
            .world()
            .player(npl.plid)
            .map_or(npl.ucid, |player| player.ucid);
        let Some(conn) = cx.world().connection(ucid) else {
            return Effects::none();
        };
        let Some(why) = self.tyre_violation(
            npl.cname,
            Handicap::new(npl.h_mass, npl.h_tres),
            &npl.tyres,
            self.connected.get(&ucid).copied(),
            active_combo_meta(cx),
        ) else {
            return Effects::none();
        };
        let spec = if npl.ptype.contains(insim::insim::PlayerType::AI) {
            insim::insim::Mst::new(format!("/spec {}", npl.pname))
        } else {
            conn.spec()
        };
        Effects::new().packet(spec).message(why, conn.ucid)
    }

    pub(super) fn observe_setup(&mut self, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
        let _ = self.player_setups.insert(npl.plid, npl.clone());
        self.enforce_tyres(npl, cx)
    }

    pub(super) fn recheck_tyres(&self, cx: &Context<'_>) -> Effects<Msg> {
        self.player_setups
            .values()
            .filter(|npl| cx.world().player(npl.plid).is_some())
            .fold(Effects::none(), |effects, npl| {
                effects.and(self.enforce_tyres(npl, cx))
            })
    }
}

pub(super) fn pit(zinc: &mut Zinc, pit: &Pit, cx: &Context<'_>) -> Effects<Msg> {
    let Some(npl) = zinc.player_setups.get_mut(&pit.plid) else {
        return Effects::none();
    };
    for (current, changed) in npl.tyres.iter_mut().zip(&pit.tyres) {
        if *changed != TyreCompound::NoChange {
            *current = changed.clone();
        }
    }
    let npl = npl.clone();
    zinc.enforce_tyres(&npl, cx)
}

pub(super) fn left(
    zinc: &mut Zinc,
    event: &insim_extra::world::event::PlayerLeft,
    _: &Context<'_>,
) -> Effects<Msg> {
    let _ = zinc.player_setups.remove(&event.0.plid);
    Effects::none()
}
