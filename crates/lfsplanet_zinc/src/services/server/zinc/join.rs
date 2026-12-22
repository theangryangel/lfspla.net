//! Join-request enforcement and garage car-selection hints.

use insim::{
    core::vehicle::Vehicle,
    identifiers::{ConnectionId, PlayerId, RequestId},
    insim::{Cim, CimMode, Jrr, JrrAction, JrrStartPosition, Npl, Slc},
};
use insim_extra::{
    director::Handicap,
    kitcar::{Context, Effects},
};

use super::{
    GarageStep, Msg, Zinc,
    driver::{MTC_MAX_BYTES, fit_chat, format_handicap},
};
use crate::services::server::{
    rotation::{ZincComboEntry, ZincComboMeta},
    ui::topbar::GarageBar,
};

fn jrr_reply(ucid: ConnectionId, jrraction: JrrAction) -> Jrr {
    Jrr {
        reqi: RequestId(0),
        plid: PlayerId(0),
        ucid,
        jrraction,
        startpos: JrrStartPosition::DefaultStartPosition,
    }
}

fn reject(ucid: ConnectionId, why: impl Into<String>) -> Effects<Msg> {
    Effects::new()
        .packet(jrr_reply(ucid, JrrAction::Reject))
        .message(why, ucid)
}

impl Zinc {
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
        Some(Self::setup_rejection(car, handicap, &variants))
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

    fn vehicle_variants<'a>(
        car: Vehicle,
        meta: &'a ZincComboMeta,
    ) -> Result<Vec<&'a ZincComboEntry>, String> {
        let mut variants: Vec<&'a ZincComboEntry> =
            meta.entries.iter().filter(|e| e.vehicle == car).collect();
        if variants.is_empty() {
            return Err(format!("^1{car} is not allowed on this venue"));
        }
        variants.sort_by_key(|entry| (entry.handicap.intake_restriction, entry.handicap.mass));
        Ok(variants)
    }

    fn format_garage_variant(entry: &ZincComboEntry, index: usize, total: usize) -> String {
        let setup = format_handicap(entry.handicap).unwrap_or_else(|| "Unrestricted".into());
        let tyres = if entry.tyres.is_empty() {
            String::new()
        } else {
            format!(" ^8| ^7Tyres: ^3{}", entry.tyres.names().join(", "))
        };
        let counter = if total > 1 {
            format!(" ^8({}/{total})", index + 1)
        } else {
            String::new()
        };
        let tail = format!("{counter}^7: {setup}{tyres}");
        let car = crate::models::vehicle::vehicle_label(entry.vehicle, entry.name.as_deref());
        // Preserve setup and tyres if a mod has a very long name.
        let car = fit_chat(car, MTC_MAX_BYTES.saturating_sub(2 + tail.len()));
        fit_chat(format!("^3{car}{tail}"), MTC_MAX_BYTES)
    }

    /// Build the garage / car-select topbar view when the connection is in
    /// `CimMode::Garage` or `CimMode::CarSelect`.
    pub(crate) fn garage_bar(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<GarageBar> {
        let &index = self.garage_ui.get(&ucid)?;
        if self.is_setting_up(cx) {
            return None;
        }
        let meta = self.active_combo_meta(cx)?;
        let venue = meta.display_name.clone();
        let Some(car) = selected_vehicle(cx, ucid) else {
            return Some(GarageBar {
                venue,
                text: "^8Select a car to see required setup".into(),
                variant_count: 0,
            });
        };
        match Self::vehicle_variants(car, meta) {
            Ok(variants) => {
                let total = variants.len();
                let clamped = index % total;
                Some(GarageBar {
                    venue,
                    text: Self::format_garage_variant(variants[clamped], clamped, total),
                    variant_count: total,
                })
            }
            Err(text) => Some(GarageBar {
                venue,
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
        let Some(meta) = self.active_combo_meta(cx) else {
            return;
        };
        let Some(car) = selected_vehicle(cx, ucid) else {
            return;
        };
        let Ok(variants) = Self::vehicle_variants(car, meta) else {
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
/// players yet), and waits for the answer. Let them out only if their vehicle,
/// handicap, and tyres match the active venue.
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

    if zinc.lobby_vote().is_some() {
        return refuse("^3Vote for the next combo first".into());
    }
    let Some(meta) = (!zinc.is_setting_up(cx))
        .then(|| zinc.active_combo_meta(cx))
        .flatten()
    else {
        return refuse("^3Setting up, please wait...".into());
    };

    if let Some(why) = Zinc::venue_setup_hint(npl.cname, handicap, meta) {
        return refuse(why);
    }
    if let Some(why) = Zinc::tyre_violation(npl.cname, handicap, &npl.tyres, meta) {
        return refuse(why);
    }
    Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Spawn))
}
