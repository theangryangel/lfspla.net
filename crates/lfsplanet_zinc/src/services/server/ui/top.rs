//! The `!top` leaderboard: one page of standings at a time, loaded on demand.

use insim_extra::ui::Node;

use super::dialog::{Align, Dialog, table_header, table_row};

pub(crate) const PER_PAGE: usize = 8;
const WIDTH: u16 = 86;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopEntry {
    pub(crate) position: usize,
    pub(crate) uname: String,
    pub(crate) points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopPage {
    /// 0-based page index.
    pub(crate) page: usize,
    /// Total pages (at least 1).
    pub(crate) pages: usize,
    pub(crate) entries: Vec<TopEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TopView {
    Loading { page: usize },
    Loaded(TopPage),
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TopOut {
    Page(usize),
    Close,
}

pub(crate) fn render<M: Clone>(view: &TopView, map: impl Fn(TopOut) -> M) -> Node<M> {
    let mut dialog = Dialog::new("Top drivers").width(WIDTH);
    match view {
        TopView::Loading { page } => {
            dialog = dialog.line(format!("Loading page {}...", page + 1));
        }
        TopView::Error => {
            dialog = dialog.line("Could not load standings right now. Please try again.");
        }
        TopView::Loaded(data) => {
            dialog = dialog.child(table_header(&[
                (18, Align::Center, "Position"),
                (48, Align::Left, "Driver"),
                (18, Align::Right, "Points"),
            ]));
            if data.entries.is_empty() {
                dialog = dialog.line("No points yet - finish a race cleanly!");
            }
            for (index, entry) in data.entries.iter().enumerate() {
                dialog = dialog.child(table_row(
                    index,
                    &[
                        (18, Align::Center, &entry.position.to_string()),
                        (48, Align::Left, &entry.uname),
                        (18, Align::Right, &entry.points.to_string()),
                    ],
                ));
            }
            if data.pages > 1 {
                dialog = dialog.pagination(data.page, data.pages, |p| map(TopOut::Page(p)));
            }
        }
    }
    dialog.close(map(TopOut::Close)).build()
}
