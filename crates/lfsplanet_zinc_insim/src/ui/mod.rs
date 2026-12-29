//! In-game InSim UI components, using one shared dialog shell.

pub(crate) mod cars;
pub(super) mod dialog;
mod help;
pub(crate) mod prompts;
pub(crate) mod stats;
pub(crate) mod top;
pub(crate) mod topbar;
mod vote;

use insim::identifiers::ConnectionId;
use insim_extra::{
    kitcar::Context,
    ui::{self, Node, Ui},
};

use super::zinc::{Msg, OpenDialog, Panel, Zinc};

pub(crate) const BUTTON_HEIGHT: u16 = 5;

/// Temporary prompts and the player's open dialog, if any.
pub(crate) fn view(
    zinc: &Zinc,
    ucid: ConnectionId,
    ui: &mut Ui<'_, Msg>,
    cx: &Context<'_>,
) -> Option<Node<Msg>> {
    let _ = cx.world().connection(ucid)?;
    if cx.world().lobby_track().is_some()
        && let Some(vote) = zinc.lobby_vote()
    {
        return Some(vote::render(ucid, vote, ui));
    }
    let mut root = ui::container()
        .with_child(topbar::render(zinc, ucid, cx, ui))
        .with_child(prompts::render(zinc, ucid, cx, ui));
    let dialog = match zinc.dialog(ucid) {
        Some(OpenDialog::Help) => Some(help::render(
            ucid,
            ucid.local()
                || cx
                    .world()
                    .connection(ucid)
                    .is_some_and(|connection| connection.admin),
            zinc.motd().is_some(),
        )),
        Some(OpenDialog::Welcome(page)) => zinc.motd().map(|motd| motd.render(ucid, *page)),
        Some(OpenDialog::Cars(_)) => zinc.cars_page(ucid, cx).map(|page| {
            cars::render(
                &page,
                |p| Msg::CarsPage(ucid, p),
                Msg::Close(Panel::Cars, ucid),
            )
        }),
        Some(OpenDialog::Stats) => Some(stats::render(
            zinc.driver(ucid),
            Msg::Close(Panel::Stats, ucid),
        )),
        Some(OpenDialog::Top(top)) => Some(top::render(ucid, top)),
        None => None,
    };
    if let Some(dialog) = dialog {
        root = root.with_child(dialog);
    }
    Some(root)
}
