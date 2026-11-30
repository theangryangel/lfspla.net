//! The `!top` leaderboard: one page of standings at a time, loaded on demand.

use insim_extra::ui::{self, Component, Effects, Node, Ui, components::style};

pub(crate) const PER_PAGE: usize = 8;
const WIDTH: u16 = 60;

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

#[derive(Debug, Default)]
pub(crate) struct Leaderboard;

impl Component for Leaderboard {
    type Msg = TopOut;
    type Out = TopOut;
    type Props<'a> = &'a TopView;

    fn update(&mut self, msg: TopOut) -> Effects<TopOut, TopOut> {
        Effects::new().emit(msg)
    }

    fn render(&self, view: &TopView, _: &mut Ui<'_, TopOut>) -> Node<TopOut> {
        let arrow = |label: &str, target: Option<usize>| match target {
            Some(page) => ui::clickable(label, style::panel(), TopOut::Page(page)).w(10),
            None => ui::text(label, style::muted()).w(10),
        };
        let (aside, rows, prev, next) = match view {
            TopView::Loading { page } => (
                format!("page {}", page + 1),
                vec!["^8Loading...".to_string()],
                None,
                None,
            ),
            TopView::Error => (
                String::new(),
                vec!["^1Could not load standings right now".to_string()],
                None,
                None,
            ),
            TopView::Loaded(data) => {
                let rows = if data.entries.is_empty() {
                    vec!["^7No points yet - finish a race cleanly!".to_string()]
                } else {
                    data.entries
                        .iter()
                        .map(|entry| {
                            format!(
                                "^7{}. {} ^8- ^2{}",
                                entry.position, entry.uname, entry.points
                            )
                        })
                        .collect()
                };
                let prev = data.page.checked_sub(1);
                let next = (data.page + 1 < data.pages).then_some(data.page + 1);
                (
                    format!("page {} of {}", data.page + 1, data.pages),
                    rows,
                    prev,
                    next,
                )
            }
        };
        let mut dialog = ui::components::dialog("Top drivers")
            .width(WIDTH)
            .lines(rows);
        if !aside.is_empty() {
            dialog = dialog.aside(aside);
        }
        dialog
            .button(arrow("<", prev))
            .button(ui::clickable("Close", style::action(), TopOut::Close))
            .button(arrow(">", next))
            .build()
            .position_absolute()
            .top(50)
            .left((200 - WIDTH) / 2)
    }
}
