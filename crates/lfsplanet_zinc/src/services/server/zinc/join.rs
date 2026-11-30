//! Join-request enforcement and garage car-selection hints.

use insim::{
    core::vehicle::Vehicle,
    identifiers::{ConnectionId, PlayerId, RequestId},
    insim::{Jrr, JrrAction, JrrStartPosition, Npl, PlayerType, Slc, TyreCompound},
};
use insim_extra::kitcar::{Context, Effects, director::Handicap};

use super::{
    Msg, Zinc, active_combo, active_combo_meta,
    licence::{Driver, format_handicap, format_with_cars},
};
use crate::{safety::format_rating, services::server::rotation::ZincComboMeta};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct PendingJoin {
    pub(super) vehicle: Vehicle,
    pub(super) handicap: Handicap,
    pub(super) tyres: [TyreCompound; 4],
}

pub(super) fn jrr_reply(ucid: ConnectionId, jrraction: JrrAction) -> Jrr {
    Jrr {
        reqi: RequestId(0),
        plid: PlayerId(0),
        ucid,
        jrraction,
        startpos: JrrStartPosition::DefaultStartPosition,
    }
}

impl Zinc {
    fn safety_hint(
        &self,
        driver: Driver,
        car: Vehicle,
        handicap: Option<Handicap>,
        meta: Option<&ZincComboMeta>,
    ) -> Option<String> {
        if let Some(min) = meta.and_then(|m| m.min_safety_rating)
            && driver.safety_rating < min
        {
            return Some(format!(
                "^1This venue requires SR ^3{}^1 - your SR is ^3{}",
                format_rating(min),
                format_rating(driver.safety_rating)
            ));
        }
        let variant_min = meta
            .and_then(|m| m.resolve_entry(car, handicap))
            .and_then(|entry| entry.min_safety_rating)
            .filter(|&min| driver.safety_rating < min);
        let min =
            variant_min.or_else(|| driver.safety_required_for(&self.ladder, car, handicap))?;
        Some(format!(
            "^1{car} requires SR ^3{}^1 - your SR is ^3{}",
            format_rating(min),
            format_rating(driver.safety_rating)
        ))
    }

    pub(super) fn check_licence(
        &self,
        ucid: ConnectionId,
        uname: &str,
        setup: &PendingJoin,
        driver: Driver,
        combo_meta: Option<&ZincComboMeta>,
    ) -> Effects<Msg> {
        let car = setup.vehicle;
        let actual_handicap = setup.handicap;
        let tyres = &setup.tyres;
        let effective_handicap = combo_meta.map_or(actual_handicap, |meta| {
            meta.effective_handicap(car, actual_handicap)
        });

        if let Some(why) = self.safety_hint(driver, car, Some(effective_handicap), combo_meta) {
            tracing::info!(uname, %car, %why, "join refused");
            return Effects::new()
                .packet(jrr_reply(ucid, JrrAction::Reject))
                .message(why, ucid);
        }

        if let Some(why) =
            self.tyre_violation(car, actual_handicap, tyres, Some(driver), combo_meta)
        {
            return Effects::new()
                .packet(jrr_reply(ucid, JrrAction::Reject))
                .message(why, ucid);
        }

        if driver.can_drive(&self.ladder, car, effective_handicap) {
            return Effects::new().packet(jrr_reply(ucid, JrrAction::Spawn));
        }

        let why = if let Some(best) = driver.best_unlocked_for(&self.ladder, car)
            && let Some(label) = best.handicap_label()
        {
            format!("^1{car} requires ^3{label}^1 for your licence (set in garage)")
        } else {
            let prefix = format!("^1You haven't unlocked the {car} yet ^8- your cars: ^3");
            format_with_cars(&prefix, driver, &self.ladder, "")
        };
        tracing::info!(uname, %car, %why, "join refused");
        Effects::new()
            .packet(jrr_reply(ucid, JrrAction::Reject))
            .message(why, ucid)
    }
}

/// Hint the driver in chat when they select a car in the garage that is locked,
/// disallowed on the current venue, or requires a performance restriction.
pub(super) fn car_selected(zinc: &mut Zinc, slc: &Slc, cx: &Context<'_>) -> Effects<Msg> {
    let effects = zinc.car_selection_hint(slc, cx);
    let Some(&driver) = zinc.connected.get(&slc.ucid) else {
        return effects;
    };
    let choices = active_combo_meta(cx)
        .and_then(|m| m.single_entry(slc.cname))
        .map(|e| &e.tyres)
        .filter(|tyres| !tyres.is_empty())
        .or_else(|| {
            driver
                .best_unlocked_for(&zinc.ladder, slc.cname)
                .map(|e| &e.tyres)
        });
    if let Some(choices) = choices.filter(|tyres| !tyres.is_empty()) {
        return effects.message(
            format!(
                "^3{} ^7allows tyres: ^3{}",
                slc.cname,
                choices.names().join(", ")
            ),
            slc.ucid,
        );
    }
    effects
}

impl Zinc {
    fn car_selection_hint(&self, slc: &Slc, cx: &Context<'_>) -> Effects<Msg> {
        if slc.ucid == ConnectionId::LOCAL || slc.cname == Vehicle::Unknown {
            return Effects::none();
        }
        let Some(&driver) = self.connected.get(&slc.ucid) else {
            return Effects::none();
        };
        let car = slc.cname;

        let meta = active_combo_meta(cx);
        if let Some(meta) = meta
            && !meta.entries.iter().any(|e| e.vehicle == car)
        {
            return Effects::new()
                .message(format!("^1{car} is not allowed on this venue"), slc.ucid);
        }
        if let Some(why) = self.safety_hint(driver, car, None, meta) {
            return Effects::new().message(why, slc.ucid);
        }
        if let Some(meta) = meta
            && let Some(entry) = meta.single_entry(car)
        {
            if !driver.can_drive(&self.ladder, car, entry.handicap) {
                return Effects::new().message(self.locked_hint(car), slc.ucid);
            }
            if let Some(label) = format_handicap(entry.handicap) {
                return Effects::new().message(
                    format!("^3{car} ^7runs with ^3{label} ^8(applied automatically)"),
                    slc.ucid,
                );
            }
            return Effects::none();
        }

        match driver.best_unlocked_for(&self.ladder, car) {
            None => Effects::new().message(self.locked_hint(car), slc.ucid),
            Some(best) => match best.handicap_label() {
                Some(label) => Effects::new().message(
                    format!("^3{car} ^7requires ^3{label} ^7for your licence (set in garage)"),
                    slc.ucid,
                ),
                None => Effects::none(),
            },
        }
    }

    fn locked_hint(&self, car: Vehicle) -> String {
        match self.ladder.min_points_for(car) {
            Some(pts) => {
                let unit = if pts == 1 { "pt" } else { "pts" };
                format!("^1{car} is locked ^8(requires {pts} {unit})")
            }
            None => format!("^1{car} is not on the ZINC licence ladder"),
        }
    }
}

/// LFS asks before anyone takes the track (a join request: an `Npl` with no
/// players yet), and waits for the answer. Let them out only in a car they've
/// unlocked.
pub(super) fn join_request(zinc: &mut Zinc, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
    if npl.nump != 0 {
        let handicap = Handicap::new(npl.h_mass, npl.h_tres);
        if let Some(race) = &mut zinc.race {
            race.set_handicap(cx.world(), npl.plid, handicap);
        }
        return zinc.observe_setup(npl, cx);
    }
    let world = cx.world();
    let refuse = |why: String| {
        let uname = world
            .connection(npl.ucid)
            .map_or_default(|conn| conn.uname.as_str());
        tracing::info!(uname, car = %npl.cname, %why, "join refused");
        Effects::new()
            .packet(jrr_reply(npl.ucid, JrrAction::Reject))
            .message(why, npl.ucid)
    };

    if let Some(combo) = active_combo(cx).filter(|combo| !combo.vehicles.is_empty())
        && !combo
            .vehicles
            .iter()
            .any(|allowed| allowed.vehicle == npl.cname)
    {
        let cars: Vec<String> = combo
            .vehicles
            .iter()
            .map(|allowed| allowed.vehicle.to_string())
            .collect();
        return refuse(format!(
            "^1{} only allows ^3{}",
            combo.track,
            cars.join(" ")
        ));
    }

    if let Some(why) = zinc.tyre_violation(
        npl.cname,
        Handicap::new(npl.h_mass, npl.h_tres),
        &npl.tyres,
        None,
        active_combo_meta(cx),
    ) {
        return refuse(why);
    }

    let Some(conn) = world
        .connection(npl.ucid)
        .filter(|_| !npl.ptype.contains(PlayerType::AI))
    else {
        return Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Spawn));
    };
    let handicap = Handicap::new(npl.h_mass, npl.h_tres);
    let setup = PendingJoin {
        vehicle: npl.cname,
        handicap,
        tyres: npl.tyres.clone(),
    };
    let combo_meta = active_combo_meta(cx);
    if let Some(&driver) = zinc.connected.get(&npl.ucid) {
        return zinc.check_licence(npl.ucid, &conn.uname, &setup, driver, combo_meta);
    }
    if zinc.store.has_database() {
        let _ = zinc.pending_joins.insert(npl.ucid, setup);
        return Effects::none();
    }
    zinc.check_licence(npl.ucid, &conn.uname, &setup, Driver::default(), combo_meta)
}
