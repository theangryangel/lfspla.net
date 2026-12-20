//! The `!top` / `!rank` leaderboard: one page of standings at a time, loaded on demand.

use insim::{identifiers::ConnectionId, insim::BtnStyle};
use insim_extra::ui::{self, Node};

use super::dialog::{Align, Dialog, table_header, table_row_styled};
use crate::{
    safety::format_rating,
    services::server::zinc::{Msg, Panel},
};

pub(crate) const PER_PAGE: usize = 8;
const WIDTH: u16 = 96;
const COLS: [u16; 4] = [14, 46, 18, 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TopTarget {
    /// 0-based page index.
    Page(usize),
    /// Jump to the requesting driver's own page.
    Me,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopEntry {
    pub(crate) position: usize,
    pub(crate) uname: String,
    pub(crate) points: u32,
    pub(crate) safety_rating: i16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopPage {
    /// 0-based page index.
    pub(crate) page: usize,
    /// Total pages (at least 1).
    pub(crate) pages: usize,
    pub(crate) entries: Vec<TopEntry>,
    pub(crate) me_uname: String,
    /// 0-based page containing the requesting driver, if ranked.
    pub(crate) me_page: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TopView {
    Loading { target: TopTarget },
    Loaded(TopPage),
    Error,
}

pub(crate) fn render(ucid: ConnectionId, view: &TopView) -> Node<Msg> {
    let mut dialog = Dialog::new("Leaderboard").width(WIDTH);
    match view {
        TopView::Loading { target } => {
            let line = match target {
                TopTarget::Page(page) => format!("Loading page {}...", page + 1),
                TopTarget::Me => "Loading your rank...".to_owned(),
            };
            dialog = dialog.line(line);
        }
        TopView::Error => {
            dialog = dialog.line("Could not load standings right now. Please try again.");
        }
        TopView::Loaded(data) => {
            dialog = dialog.child(table_header(&[
                (COLS[0], Align::Center, "Pos"),
                (COLS[1], Align::Left, "Driver"),
                (COLS[2], Align::Right, "Points"),
                (COLS[3], Align::Right, "SR"),
            ]));
            if data.entries.is_empty() {
                dialog = dialog.line("No points yet - finish a race cleanly!");
            }
            for (index, entry) in data.entries.iter().enumerate() {
                let style = if entry.uname.eq_ignore_ascii_case(&data.me_uname) {
                    BtnStyle::default().yellow()
                } else {
                    BtnStyle::default().white()
                };
                let position = entry.position.to_string();
                let points = entry.points.to_string();
                let sr = format_rating(entry.safety_rating);
                dialog = dialog.child(table_row_styled(
                    index,
                    &[
                        (COLS[0], Align::Center, &position, style),
                        (COLS[1], Align::Left, &entry.uname, style),
                        (COLS[2], Align::Right, &points, style),
                        (COLS[3], Align::Right, &sr, style),
                    ],
                ));
            }
            if data.me_page.is_none() && !data.entries.is_empty() {
                dialog = dialog
                    .child(ui::container().h(1))
                    .line("You are unranked - finish a race cleanly.");
            }
            if data.pages > 1 {
                dialog = dialog
                    .pagination(data.page, data.pages, |p| {
                        Msg::TopNavigate(ucid, TopTarget::Page(p))
                    })
                    .footer_button(
                        "Top",
                        (data.page > 0).then_some(Msg::TopNavigate(ucid, TopTarget::Page(0))),
                    )
                    .footer_button(
                        "Me",
                        data.me_page
                            .filter(|&page| page != data.page)
                            .map(|_| Msg::TopNavigate(ucid, TopTarget::Me)),
                    );
            }
        }
    }
    dialog.close(Msg::Close(Panel::Top, ucid)).build()
}
