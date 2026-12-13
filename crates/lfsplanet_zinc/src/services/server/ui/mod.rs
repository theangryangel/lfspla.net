//! In-game InSim UI components, using one shared dialog shell.

pub(crate) mod cars;
pub(super) mod dialog;
mod help;
pub(crate) mod prompts;
pub(crate) mod rank;
pub(crate) mod top;
pub(crate) mod topbar;

use insim::identifiers::ConnectionId;
use insim_extra::{
    kitcar::Context,
    ui::{self, Child, Node, Ui},
};

use super::zinc::{Msg, OpenDialog, Panel, Zinc};
use cars::CarsOut;
use rank::RankCard;
use top::TopOut;

const BUTTON_HEIGHT: u16 = 5;

/// Temporary prompts and the player's open dialog, if any.
pub(crate) fn view(
    zinc: &Zinc,
    ucid: ConnectionId,
    ui: &mut Ui<'_, Msg>,
    cx: &Context<'_>,
) -> Option<Node<Msg>> {
    let _ = cx.world().connection(ucid)?;
    let mut root = ui::container()
        .with_child(topbar::render(zinc, ucid, cx, ui))
        .with_child(prompts::render(zinc, ucid, cx, ui));
    if let Some(combo_id) = zinc.lobby_cars_prompt(ucid, cx, ui) {
        root = root.with_child(
            ui.child(
                Child::new(|| cars::LobbyGuide)
                    .key(combo_id.to_owned())
                    .on(move |()| Msg::ShowLobbyCars(ucid)),
            ),
        );
    }
    let dialog = match zinc.dialog(ucid) {
        Some(OpenDialog::Help(_)) => Some(help::render(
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
            cars::render(&page, |out| match out {
                CarsOut::Close => Msg::Close(Panel::Cars, ucid),
                action => Msg::CarsNavigate(ucid, action),
            })
        }),
        Some(OpenDialog::Rank(rank)) => Some(ui.child(
            Child::with_props(rank, RankCard::default).on(move |()| Msg::Close(Panel::Rank, ucid)),
        )),
        Some(OpenDialog::Top(top)) => Some(top::render(top, |out| match out {
            TopOut::Page(page) => Msg::TopPage(ucid, page),
            TopOut::Close => Msg::Close(Panel::Top, ucid),
        })),
        None => None,
    };
    if let Some(dialog) = dialog {
        root = root.with_child(dialog);
    }
    Some(root)
}
