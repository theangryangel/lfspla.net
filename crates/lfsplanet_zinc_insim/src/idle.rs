//! Minimal idle Kitcar service when neither ZINC nor a special event is active.
//!
//! Because ZINC connects with `IsiFlags::REQ_JOIN`, LFS stalls join requests
//! unless a service replies with `IS_JRR`. `Idle` accepts every join request
//! without enforcing vehicle/tyre rules and displays a topbar indicator in both
//! the garage/lobby and on track.

use std::collections::HashSet;

use insim::{
    identifiers::ConnectionId,
    insim::{BtnStyle, Cim, CimMode, JrrAction, Npl},
};
use insim_extra::{
    kitcar::{Context, Effects, services::router::Router},
    ui::{self, Node, Ui},
    world::event::Disconnected,
};

use super::{
    guard::jrr_reply,
    ui::{
        BUTTON_HEIGHT,
        topbar::{GARAGE_RIGHT_INSET, RIGHT_INSET, WIDTH},
    },
};

#[derive(Debug, Default)]
pub(crate) struct Idle {
    in_garage: HashSet<ConnectionId>,
}

pub(crate) fn router() -> Router<Idle> {
    Router::new(Idle::default())
        .on(interface_mode_changed)
        .on(connection_left)
        .on(join_request)
        .view(view)
}

fn interface_mode_changed(state: &mut Idle, cim: &Cim, _: &Context<'_>) -> Effects<()> {
    if cim.ucid == ConnectionId::LOCAL {
        return Effects::none();
    }
    match cim.mode {
        CimMode::Garage(_) | CimMode::CarSelect => {
            let _ = state.in_garage.insert(cim.ucid);
        }
        _ => {
            let _ = state.in_garage.remove(&cim.ucid);
        }
    }
    Effects::none()
}

fn connection_left(state: &mut Idle, event: &Disconnected, _: &Context<'_>) -> Effects<()> {
    let _ = state.in_garage.remove(&event.ucid);
    Effects::none()
}

fn join_request(_: &mut Idle, npl: &Npl, _: &Context<'_>) -> Effects<()> {
    if npl.nump == 0 {
        Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Spawn))
    } else {
        Effects::none()
    }
}

fn view(
    state: &Idle,
    ucid: ConnectionId,
    _: &mut Ui<'_, ()>,
    cx: &Context<'_>,
) -> Option<Node<()>> {
    let _ = cx.world().connection(ucid)?;
    let in_lobby = cx.world().session().is_none();
    let right = if in_lobby || state.in_garage.contains(&ucid) {
        GARAGE_RIGHT_INSET
    } else {
        RIGHT_INSET
    };
    let style = BtnStyle::default().light().white();
    Some(
        ui::text("^7lfspla^3.net ^8| ^3Idle", style)
            .always_on()
            .position_fixed()
            .top(0)
            .right(right)
            .w(WIDTH)
            .h(BUTTON_HEIGHT),
    )
}
