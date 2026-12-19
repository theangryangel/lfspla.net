//! The `!rank` card: one driver's standing, loaded on demand when opened.

use insim::insim::BtnStyle;
use insim_extra::ui::{Component, Effects, Node, Ui};

use super::dialog::{Align, Dialog, table_row_styled};
use crate::safety::format_rating;

const WIDTH: u16 = 78;

/// Where a driver stands among everyone with a recorded race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) position: Option<usize>,
    pub(crate) of: usize,
    pub(crate) points: u32,
    pub(crate) yellows: u32,
    pub(crate) collisions: u32,
    pub(crate) safety_rating: i16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RankView {
    Loading,
    Loaded(Standing),
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RankMsg {
    Close,
}

#[derive(Debug, Default)]
pub(crate) struct RankCard;

impl Component for RankCard {
    type Msg = RankMsg;
    type Out = ();
    type Props<'a> = &'a RankView;

    fn update(&mut self, msg: RankMsg) -> Effects<RankMsg> {
        match msg {
            RankMsg::Close => Effects::new().emit(()),
        }
    }

    fn render(&self, view: &RankView, _: &mut Ui<'_, RankMsg>) -> Node<RankMsg> {
        let mut dialog = Dialog::new("Your rank and stats").width(WIDTH);
        match view {
            RankView::Loading => {
                dialog = dialog.line("Loading...");
            }
            RankView::Error => {
                dialog = dialog.line("Could not load your rank right now. Please try again.");
            }
            RankView::Loaded(standing) => {
                let position = standing.position.map_or_else(
                    || "Unranked - finish a race cleanly".to_string(),
                    |position| format!("#{position} of {}", standing.of),
                );
                for (index, (label, value)) in [
                    ("Position", position),
                    ("Points", standing.points.to_string()),
                    ("Safety rating", format_rating(standing.safety_rating)),
                    ("Yellow flags", standing.yellows.to_string()),
                    ("Collisions", standing.collisions.to_string()),
                ]
                .into_iter()
                .enumerate()
                {
                    dialog = dialog.child(table_row_styled(
                        index,
                        &[
                            (26, Align::Left, label, BtnStyle::default().yellow()),
                            (50, Align::Right, &value, BtnStyle::default().white()),
                        ],
                    ));
                }
            }
        }
        dialog.close(RankMsg::Close).build()
    }
}
