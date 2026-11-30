//! The `!top` leaderboard: one page of standings at a time, loaded on demand.

use insim_extra::ui::Node;

use super::dialog::{Dialog, secondary_style, table_row, text_style};

pub(crate) const PER_PAGE: usize = 8;
const WIDTH: u16 = 92;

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
            dialog = dialog.child(table_row(
                &[(14, "Position"), (50, "Driver"), (20, "Points")],
                secondary_style(),
            ));
            if data.entries.is_empty() {
                dialog = dialog.line("No points yet - finish a race cleanly!");
            }
            for entry in &data.entries {
                dialog = dialog.child(table_row(
                    &[
                        (14, &entry.position.to_string()),
                        (50, &entry.uname),
                        (20, &entry.points.to_string()),
                    ],
                    text_style(),
                ));
            }
            if data.pages > 1 {
                dialog = dialog.pagination(data.page, data.pages, |p| map(TopOut::Page(p)));
            }
        }
    }
    dialog.button("Close", map(TopOut::Close)).build()
}
