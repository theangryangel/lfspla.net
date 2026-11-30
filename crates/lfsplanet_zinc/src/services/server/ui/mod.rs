//! In-game InSim UI components: topbar, `!rank` card, and `!top` leaderboard.

pub(crate) mod rank;
pub(crate) mod top;
pub(crate) mod topbar;

use insim::identifiers::ConnectionId;
use insim_extra::{
    kitcar::Context,
    ui::{self, Child, Node, Ui},
};

use super::zinc::{Msg, Panel, Zinc};
use rank::RankCard;
use top::{Leaderboard, TopOut};
use topbar::Topbar;

/// The topbar, always, and each panel while open.
pub(crate) fn view(
    zinc: &Zinc,
    ucid: ConnectionId,
    ui: &mut Ui<'_, Msg>,
    cx: &Context<'_>,
) -> Option<Node<Msg>> {
    let topbar = Topbar::of(zinc, ucid, cx, ui).render();
    let _ = cx.world().connection(ucid)?;
    let close_rank = move |()| Msg::Close(Panel::Rank, ucid);
    let top_out = move |out: TopOut| match out {
        TopOut::Page(page) => Msg::TopPage(ucid, page),
        TopOut::Close => Msg::Close(Panel::Top, ucid),
    };
    let mut root = ui::container().with_child(topbar);
    if let Some(rank) = zinc.rank_view(ucid) {
        root = root.with_child(ui.child(Child::with_props(rank, RankCard::default).on(close_rank)));
    }
    if let Some(top) = zinc.top_view(ucid) {
        root = root.with_child(ui.child(Child::with_props(top, Leaderboard::default).on(top_out)));
    }
    Some(root)
}
