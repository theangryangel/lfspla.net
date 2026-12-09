//! In-game InSim UI components, using one shared dialog shell.

pub(crate) mod cars;
pub(super) mod dialog;
pub(crate) mod rank;
pub(crate) mod top;
pub(crate) mod topbar;

use insim::identifiers::ConnectionId;
use insim_extra::{
    kitcar::Context,
    ui::{self, Child, Node, Ui},
};

use super::zinc::{Msg, Panel, Zinc};
use cars::CarsOut;
use rank::RankCard;
use top::TopOut;

const BUTTON_HEIGHT: u16 = 5;

/// The topbar, always, and each panel while open.
pub(crate) fn view(
    zinc: &Zinc,
    ucid: ConnectionId,
    ui: &mut Ui<'_, Msg>,
    cx: &Context<'_>,
) -> Option<Node<Msg>> {
    let _ = cx.world().connection(ucid)?;
    let mut root = ui::container().with_child(topbar::render(zinc, ucid, cx, ui));
    if let Some((round, selected, deadline)) = zinc.vote_prompt(cx, ucid) {
        let seconds = ui.countdown(deadline);
        let width = 72;
        let inner = dialog::inner_width(width);
        let choices = ui::row([(true, "^2Enjoyed it"), (false, "^1Not for me")].map(
            |(up, label)| {
                ui::clickable(
                    label,
                    insim::insim::BtnStyle::default().dark(),
                    Msg::Vote { ucid, round, up },
                )
                .w((inner - 2) / 2)
                .h(BUTTON_HEIGHT)
                .flex_shrink(0)
            },
        ))
        .w(inner)
        .gap(2)
        .mt(1);
        let mut dialog = dialog::Dialog::new("How was that round?")
            .width(width)
            .close(Msg::DismissVote { ucid, round })
            .line("Did you enjoy this track and car combination? Your feedback helps us improve the racing.");
        if let Some(up) = selected {
            dialog = dialog.line(if up {
                "^2You enjoyed it. You can change your choice."
            } else {
                "^1Not for you. You can change your choice."
            });
        }
        return Some(
            root.with_child(
                dialog
                    .line(format!(
                        "Optional. Closes in {seconds}s or when the session ends."
                    ))
                    .child(choices)
                    .build(),
            ),
        );
    }
    if let Some(page) = zinc.cars_page(ucid, cx) {
        root = root.with_child(cars::render(&page, |out| match out {
            CarsOut::Close => Msg::Close(Panel::Cars, ucid),
            action => Msg::CarsNavigate(ucid, action),
        }));
    }
    if let Some(rank) = zinc.rank_view(ucid) {
        root = root.with_child(ui.child(
            Child::with_props(rank, RankCard::default).on(move |()| Msg::Close(Panel::Rank, ucid)),
        ));
    }
    if let Some(top) = zinc.top_view(ucid) {
        root = root.with_child(top::render(top, |out| match out {
            TopOut::Page(page) => Msg::TopPage(ucid, page),
            TopOut::Close => Msg::Close(Panel::Top, ucid),
        }));
    }
    Some(root)
}
