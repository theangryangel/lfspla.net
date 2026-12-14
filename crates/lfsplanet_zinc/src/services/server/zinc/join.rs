//! Join-request enforcement and garage car-selection hints.

use insim::{
    core::vehicle::Vehicle,
    identifiers::{ConnectionId, PlayerId, RequestId},
    insim::{Cim, CimMode, Jrr, JrrAction, JrrStartPosition, Npl, PlayerType, Slc, TyreCompound},
};
use insim_extra::kitcar::{Context, Effects, director::Handicap};

use super::{
    GarageStep, Msg, Zinc, active_combo, active_combo_meta, director_setting_up,
    licence::{Driver, LadderEntry, MTC_MAX_BYTES, fit_chat, format_handicap},
};
use crate::{
    safety::format_rating,
    services::server::{
        rotation::{ZincComboEntry, ZincComboMeta},
        ui::topbar::GarageBar,
    },
};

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

pub(super) fn is_loaner_id(loaners: &[&ZincComboEntry], zinc_vehicle_id: &str) -> bool {
    loaners
        .iter()
        .any(|loaner| loaner.zinc_vehicle_id == zinc_vehicle_id)
}

fn reject(ucid: ConnectionId, why: impl Into<String>) -> Effects<Msg> {
    Effects::new()
        .packet(jrr_reply(ucid, JrrAction::Reject))
        .message(why, ucid)
}

impl Zinc {
    /// Effective SR floor for a venue entry (max of venue SR, entry SR, and ladder SR).
    pub(super) fn entry_min_safety_rating(
        &self,
        entry: &LadderEntry,
        venue_sr: Option<i16>,
    ) -> i16 {
        let licence_sr = self
            .ladder
            .variant_entries(entry.vehicle, entry.handicap)
            .map(|(_, candidate)| candidate.min_safety_rating.unwrap_or(0))
            .min()
            .unwrap_or(0);
        entry
            .min_safety_rating
            .max(venue_sr)
            .unwrap_or(0)
            .max(licence_sr)
    }

    /// Lowest point requirement for a venue entry on the ladder.
    pub(super) fn entry_min_points(&self, entry: &LadderEntry) -> Option<u32> {
        self.ladder
            .variant_entries(entry.vehicle, entry.handicap)
            .map(|(points, _)| points)
            .min()
    }

    /// Venue entries granted to `driver` as loaners when they have no normally
    /// unlocked, SR-eligible vehicles on `meta`.
    ///
    /// Selects all SR-eligible entries tied for the lowest
    /// `(points_required, min_safety_rating)` requirements.
    pub(super) fn loaner_entries<'a>(
        &self,
        driver: Driver,
        meta: &'a ZincComboMeta,
    ) -> Vec<&'a ZincComboEntry> {
        if meta.entries.is_empty() {
            return Vec::new();
        }
        if meta
            .min_safety_rating
            .is_some_and(|min| driver.safety_rating < min)
        {
            return Vec::new();
        }
        let sr_eligible: Vec<(&ZincComboEntry, i16)> = meta
            .entries
            .iter()
            .filter_map(|e| {
                let min_sr = self.entry_min_safety_rating(&e.entry, meta.min_safety_rating);
                (driver.safety_rating >= min_sr).then_some((e, min_sr))
            })
            .collect();
        if sr_eligible.is_empty() {
            return Vec::new();
        }
        if sr_eligible
            .iter()
            .any(|(e, _)| driver.can_drive(&self.ladder, e.entry.vehicle, e.entry.handicap))
        {
            return Vec::new();
        }
        let keyed: Vec<(&ZincComboEntry, (u32, i16))> = sr_eligible
            .into_iter()
            .map(|(e, min_sr)| {
                (
                    e,
                    (self.entry_min_points(&e.entry).unwrap_or(u32::MAX), min_sr),
                )
            })
            .collect();
        let Some(min_key) = keyed.iter().map(|(_, key)| *key).min() else {
            return Vec::new();
        };
        keyed
            .into_iter()
            .filter_map(|(e, key)| (key == min_key).then_some(e))
            .collect()
    }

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
            .and_then(|entry| entry.entry.min_safety_rating)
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
        let refuse = |why: String| {
            tracing::info!(uname, %car, %why, "join refused");
            reject(ucid, why)
        };
        if let Some(why) =
            combo_meta.and_then(|meta| Self::venue_setup_hint(car, actual_handicap, meta))
        {
            return refuse(why);
        }
        if let Some(why) = self.safety_hint(driver, car, Some(actual_handicap), combo_meta) {
            return refuse(why);
        }

        if let Some(why) =
            self.tyre_violation(car, actual_handicap, tyres, Some(driver), combo_meta)
        {
            return refuse(why);
        }

        if driver.can_drive(&self.ladder, car, actual_handicap) {
            return Effects::new().packet(jrr_reply(ucid, JrrAction::Spawn));
        }

        if combo_meta.is_some_and(|meta| {
            self.loaner_entries(driver, meta)
                .into_iter()
                .any(|e| e.entry.vehicle == car && e.entry.satisfied_by(actual_handicap))
        }) {
            tracing::info!(uname, %car, "join allowed via loaner");
            return Effects::new()
                .packet(jrr_reply(ucid, JrrAction::Spawn))
                .message(
                    format!("^3Loaner granted for {car} (no unlocked vehicles at this venue)"),
                    ucid,
                );
        }

        let variants: Vec<_> = driver
            .unlocked_entries(&self.ladder)
            .filter(|entry| entry.vehicle == car)
            .filter(|entry| {
                combo_meta.is_none_or(|meta| {
                    meta.entries.is_empty()
                        || meta.resolve_entry(car, Some(entry.handicap)).is_some()
                })
            })
            .map(|entry| entry.handicap)
            .collect();
        let why = if variants.is_empty() {
            let points = self
                .ladder
                .entries_for(car)
                .filter(|(_, entry)| entry.satisfied_by(actual_handicap))
                .map(|(points, _)| points)
                .min()
                .or_else(|| self.ladder.min_points_for(car));
            match points {
                Some(points) => format!(
                    "^1You haven't unlocked the {car} yet: requires {points} pts\n\
                     ^7You have {} pts - {} more needed. Type ^3!cars ^7for alternatives.",
                    driver.points,
                    points.saturating_sub(driver.points)
                ),
                None => format!(
                    "^1{car} is not on the ZINC licence ladder. Type ^3!cars ^1for allowed cars."
                ),
            }
        } else {
            Self::setup_rejection(car, actual_handicap, &variants, "your licence")
        };
        refuse(why)
    }

    fn venue_setup_hint(car: Vehicle, handicap: Handicap, meta: &ZincComboMeta) -> Option<String> {
        if meta.entries.is_empty() || meta.resolve_entry(car, Some(handicap)).is_some() {
            return None;
        }
        let variants: Vec<_> = meta
            .entries
            .iter()
            .filter(|entry| entry.entry.vehicle == car)
            .map(|entry| entry.entry.handicap)
            .collect();
        if variants.is_empty() {
            return Some(format!(
                "^1{car} is not allowed on this venue. Type ^3!cars ^1for allowed cars."
            ));
        }
        Some(Self::setup_rejection(
            car,
            handicap,
            &variants,
            "this venue",
        ))
    }

    fn setup_rejection(
        car: Vehicle,
        actual: Handicap,
        variants: &[Handicap],
        scope: &str,
    ) -> String {
        let actual = format_handicap(actual).unwrap_or_else(|| "unrestricted".into());
        let mut lines = vec![
            format!("^1{car}: setup does not meet the requirements for {scope}"),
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

    fn vehicle_variants<'a>(
        &'a self,
        driver: Driver,
        car: Vehicle,
        cx: &'a Context<'_>,
    ) -> Result<Vec<GarageVariant<'a>>, String> {
        let mut variants: Vec<GarageVariant<'a>> =
            if let Some(meta) = active_combo_meta(cx).filter(|meta| !meta.entries.is_empty()) {
                let entries: Vec<_> = meta
                    .entries
                    .iter()
                    .filter(|e| e.entry.vehicle == car)
                    .collect();
                if entries.is_empty() {
                    return Err(format!("^1{car} is not allowed on this venue"));
                }
                let loaners = self.loaner_entries(driver, meta);
                entries
                    .into_iter()
                    .map(|entry| {
                        let is_loaner = is_loaner_id(&loaners, &entry.zinc_vehicle_id);
                        self.build_garage_variant(
                            driver,
                            &entry.entry,
                            meta.min_safety_rating,
                            is_loaner,
                        )
                    })
                    .collect()
            } else {
                let entries: Vec<_> = self.ladder.entries_for(car).collect();
                if entries.is_empty() {
                    return Err(format!("^1{car} is not on the ZINC licence ladder"));
                }
                entries
                    .into_iter()
                    .map(|(_, entry)| self.build_garage_variant(driver, entry, None, false))
                    .collect()
            };
        // Available/unlocked variants first, then deterministic by restriction/mass.
        variants.sort_by_key(|v| {
            (
                v.access.sort_rank(),
                v.entry.handicap.intake_restriction,
                v.entry.handicap.mass,
            )
        });
        Ok(variants)
    }

    fn build_garage_variant<'a>(
        &self,
        driver: Driver,
        entry: &'a LadderEntry,
        venue_sr: Option<i16>,
        is_loaner: bool,
    ) -> GarageVariant<'a> {
        let sr = self.entry_min_safety_rating(entry, venue_sr);
        let access = if self.car_unlocked(driver, entry, sr) {
            VariantAccess::Available
        } else if is_loaner {
            VariantAccess::Loaner
        } else if let Some(points) = self
            .entry_min_points(entry)
            .filter(|&points| driver.points < points)
        {
            VariantAccess::LockedPoints(points)
        } else if sr > 0 && driver.safety_rating < sr {
            VariantAccess::LockedSafety(sr)
        } else {
            VariantAccess::Locked
        };
        GarageVariant { entry, access }
    }

    fn format_garage_variant(
        &self,
        variant: &GarageVariant<'_>,
        index: usize,
        total: usize,
    ) -> String {
        let entry = variant.entry;
        let setup = format_handicap(entry.handicap).unwrap_or_else(|| "Unrestricted".into());
        let tyres = self.ladder.effective_tyres(entry);
        let tyres = if tyres.is_empty() {
            String::new()
        } else {
            format!(" ^8| ^7Tyres: ^3{}", tyres.names().join(", "))
        };
        let access = match variant.access {
            VariantAccess::Available => "^2Available".into(),
            VariantAccess::Loaner => "^3Loaner".into(),
            VariantAccess::LockedPoints(points) => format!("^1Locked ({points} pts)"),
            VariantAccess::LockedSafety(sr) => format!("^1Req SR {}", format_rating(sr)),
            VariantAccess::Locked => "^1Locked".into(),
        };
        let counter = if total > 1 {
            format!(" ^8({}/{total})", index + 1)
        } else {
            String::new()
        };
        let tail = format!("{counter}^7: {setup}{tyres} ^8| {access}");
        let car = crate::models::vehicle::vehicle_label(entry.vehicle, entry.name.as_deref());
        // Preserve setup, tyres, and access status if a mod has a very long name.
        let car = fit_chat(car, MTC_MAX_BYTES.saturating_sub(2 + tail.len()));
        fit_chat(format!("^3{car}{tail}"), MTC_MAX_BYTES)
    }

    /// Build the garage / car-select topbar view when the connection is in
    /// `CimMode::Garage` or `CimMode::CarSelect`.
    pub(crate) fn garage_bar(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<GarageBar> {
        let &index = self.garage_ui.get(&ucid)?;
        if director_setting_up(cx) {
            return None;
        }
        let &driver = self.connected.get(&ucid)?;
        let Some(car) = selected_vehicle(cx, ucid) else {
            return Some(GarageBar {
                text: "^8Select a car to see required setup".into(),
                variant_count: 0,
            });
        };
        match self.vehicle_variants(driver, car, cx) {
            Ok(variants) => {
                let total = variants.len();
                let clamped = index % total;
                Some(GarageBar {
                    text: self.format_garage_variant(&variants[clamped], clamped, total),
                    variant_count: total,
                })
            }
            Err(text) => Some(GarageBar {
                text,
                variant_count: 0,
            }),
        }
    }

    pub(super) fn step_garage_variant(
        &mut self,
        ucid: ConnectionId,
        step: GarageStep,
        cx: &Context<'_>,
    ) {
        if !self.garage_ui.contains_key(&ucid) {
            return;
        }
        let Some(&driver) = self.connected.get(&ucid) else {
            return;
        };
        let Some(car) = selected_vehicle(cx, ucid) else {
            return;
        };
        let Ok(variants) = self.vehicle_variants(driver, car, cx) else {
            return;
        };
        let total = variants.len();
        if total <= 1 {
            return;
        }
        if let Some(slot) = self.garage_ui.get_mut(&ucid) {
            let current = *slot % total;
            *slot = match step {
                GarageStep::Prev => (current + total - 1) % total,
                GarageStep::Next => (current + 1) % total,
            };
        }
    }
}

fn selected_vehicle(cx: &Context<'_>, ucid: ConnectionId) -> Option<Vehicle> {
    cx.world()
        .connection(ucid)?
        .selected_vehicle
        .filter(|&car| car != Vehicle::Unknown)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VariantAccess {
    Available,
    Loaner,
    LockedPoints(u32),
    LockedSafety(i16),
    Locked,
}

impl VariantAccess {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Available => 0,
            Self::Loaner => 1,
            Self::LockedPoints(_) | Self::LockedSafety(_) | Self::Locked => 2,
        }
    }
}

struct GarageVariant<'a> {
    entry: &'a LadderEntry,
    access: VariantAccess,
}

/// Track when a connection enters or leaves the garage / car-select screens.
pub(super) fn interface_mode_changed(zinc: &mut Zinc, cim: &Cim, _: &Context<'_>) -> Effects<Msg> {
    if cim.ucid == ConnectionId::LOCAL {
        return Effects::none();
    }
    match cim.mode {
        CimMode::Garage(_) | CimMode::CarSelect => {
            let _ = zinc.garage_ui.entry(cim.ucid).or_default();
        }
        _ => {
            let _ = zinc.garage_ui.remove(&cim.ucid);
        }
    }
    Effects::none()
}

/// Reset the garage topbar's variant index when a player picks another car.
pub(super) fn car_selected(zinc: &mut Zinc, slc: &Slc, _: &Context<'_>) -> Effects<Msg> {
    if slc.ucid != ConnectionId::LOCAL
        && let Some(slot) = zinc.garage_ui.get_mut(&slc.ucid)
    {
        *slot = 0;
    }
    Effects::none()
}

/// LFS asks before anyone takes the track (a join request: an `Npl` with no
/// players yet), and waits for the answer. Let them out only in a car they've
/// unlocked.
pub(super) fn join_request(zinc: &mut Zinc, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
    let handicap = Handicap::new(npl.h_mass, npl.h_tres);
    if npl.nump != 0 {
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
        reject(npl.ucid, why)
    };

    if director_setting_up(cx) {
        return refuse("^3Setting up, please wait...".into());
    }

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

    let combo_meta = active_combo_meta(cx);
    let setup = PendingJoin {
        vehicle: npl.cname,
        handicap,
        tyres: npl.tyres.clone(),
    };
    let Some(conn) = world
        .connection(npl.ucid)
        .filter(|_| !npl.ptype.contains(PlayerType::AI))
    else {
        if let Some(why) =
            combo_meta.and_then(|meta| Zinc::venue_setup_hint(npl.cname, handicap, meta))
        {
            return refuse(why);
        }
        if let Some(why) = zinc.tyre_violation(npl.cname, handicap, &npl.tyres, None, combo_meta) {
            return refuse(why);
        }
        return Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Spawn));
    };

    if let Some(&driver) = zinc.connected.get(&npl.ucid) {
        return zinc.check_licence(npl.ucid, &conn.uname, &setup, driver, combo_meta);
    }
    if zinc.store.has_database() {
        if let Some(why) =
            combo_meta.and_then(|meta| Zinc::venue_setup_hint(npl.cname, handicap, meta))
        {
            return refuse(why);
        }
        if let Some(why) = zinc.tyre_violation(npl.cname, handicap, &npl.tyres, None, combo_meta) {
            return refuse(why);
        }
        let _ = zinc.pending_joins.insert(npl.ucid, setup);
        return if zinc.loading_drivers.contains(&npl.ucid) || conn.uname.is_empty() {
            Effects::none()
        } else {
            zinc.load_connecting_driver(npl.ucid, &conn.uname, &conn.pname, true)
        };
    }
    zinc.check_licence(npl.ucid, &conn.uname, &setup, Driver::default(), combo_meta)
}
