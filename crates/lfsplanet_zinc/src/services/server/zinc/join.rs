//! Join-request enforcement and garage car-selection hints.

use insim::{
    identifiers::ConnectionId,
    insim::{Cim, Npl, Pit, Slc},
};
use insim_extra::{
    director::Handicap,
    kitcar::{Context, Effects},
    world::event::PlayerLeft,
};

use super::{Msg, Zinc};
use crate::services::server::{
    guard::{VehicleGuard, reject_join},
    ui::topbar::{GarageBar, GarageStep, GarageUi},
};

impl Zinc {
    /// Build the garage / car-select topbar view when the connection is in
    /// `CimMode::Garage` or `CimMode::CarSelect`.
    pub(crate) fn garage_bar(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<GarageBar> {
        if self.is_setting_up(cx) {
            return None;
        }
        let meta = self.active_combo_meta(cx)?;
        self.garage_ui.bar(ucid, meta, cx)
    }

    pub(super) fn step_garage_variant(
        &mut self,
        ucid: ConnectionId,
        step: GarageStep,
        cx: &Context<'_>,
    ) {
        let total = self
            .active_combo_meta(cx)
            .map_or(0, |meta| GarageUi::variant_count(ucid, meta, cx));
        self.garage_ui.step_count(ucid, step, total);
    }

    pub(super) fn observe_setup(&mut self, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
        let meta = self.active_combo_meta(cx).cloned();
        self.guard.observe_setup(npl, meta.as_ref(), cx)
    }

    pub(super) fn recheck_tyres(&self, cx: &Context<'_>) -> Effects<Msg> {
        self.guard.recheck_tyres(self.active_combo_meta(cx), cx)
    }
}

/// Track when a connection enters or leaves the garage / car-select screens.
pub(super) fn interface_mode_changed(zinc: &mut Zinc, cim: &Cim, _: &Context<'_>) -> Effects<Msg> {
    zinc.garage_ui.on_cim(cim);
    Effects::none()
}

/// Reset the garage topbar's variant index when a player picks another car.
pub(super) fn car_selected(zinc: &mut Zinc, slc: &Slc, _: &Context<'_>) -> Effects<Msg> {
    zinc.garage_ui.on_slc(slc);
    Effects::none()
}

pub(super) fn pit(zinc: &mut Zinc, pit: &Pit, cx: &Context<'_>) -> Effects<Msg> {
    let meta = zinc.active_combo_meta(cx).cloned();
    zinc.guard.on_pit(pit, meta.as_ref(), cx)
}

pub(super) fn player_left(zinc: &mut Zinc, event: &PlayerLeft, _: &Context<'_>) -> Effects<Msg> {
    zinc.guard.on_player_left(event.0.plid);
    Effects::none()
}

/// LFS asks before anyone takes the track (a join request: an `Npl` with no
/// players yet), and waits for the answer. Let them out only if their vehicle,
/// handicap, and tyres match the active venue.
pub(super) fn join_request(zinc: &mut Zinc, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
    if npl.nump != 0 {
        let handicap = Handicap::new(npl.h_mass, npl.h_tres);
        if let Some(race) = &mut zinc.race {
            race.set_handicap(cx.world(), npl.plid, handicap);
        }
        return zinc.observe_setup(npl, cx);
    }

    let refuse = |why: &str| {
        let uname = cx
            .world()
            .connection(npl.ucid)
            .map_or_default(|conn| conn.uname.as_str());
        tracing::info!(uname, car = %npl.cname, why, "join refused");
        reject_join(npl.ucid, why)
    };

    if zinc.lobby_vote().is_some() {
        return refuse("^3Vote for the next combo first");
    }
    let Some(meta) = (!zinc.is_setting_up(cx))
        .then(|| zinc.active_combo_meta(cx))
        .flatten()
    else {
        return refuse("^3Setting up, please wait...");
    };

    VehicleGuard::check_join(npl, meta, cx)
}
