//! The `!rank` card: one driver's standing, loaded on demand when opened.

use insim_extra::ui::{self, Component, Effects, Node, Ui};

use crate::safety::format_rating;

/// Where a driver stands among everyone with a recorded race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub position: Option<usize>,
    pub of: usize,
    pub points: u32,
    pub yellows: u32,
    pub collisions: u32,
    pub safety_rating: i16,
    pub cars: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RankView {
    Loading,
    Loaded(Standing),
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Close;

#[derive(Debug, Default)]
pub struct RankCard;

/// Maximum visible characters per wrapped `Cars:` line inside the 48-wide dialog.
const CARS_LINE_MAX_CHARS: usize = 42;

fn wrap_cars(cars: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for token in cars.split_whitespace() {
        let limit = if lines.is_empty() {
            CARS_LINE_MAX_CHARS.saturating_sub("Cars: ".len())
        } else {
            CARS_LINE_MAX_CHARS
        };
        if !current.is_empty() && current.len() + 1 + token.len() > limit {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(token);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

impl Component for RankCard {
    type Msg = Close;
    type Out = ();
    type Props<'a> = &'a RankView;

    fn update(&mut self, Close: Close) -> Effects<Close> {
        Effects::new().emit(())
    }

    fn render(&self, view: &RankView, _: &mut Ui<'_, Close>) -> Node<Close> {
        let mut dialog = ui::components::dialog("Your rank").width(48);
        match view {
            RankView::Loading => {
                dialog = dialog.line("^8Loading...");
            }
            RankView::Error => {
                dialog = dialog.line("^1Could not load your rank right now");
            }
            RankView::Loaded(standing) => {
                let position = match standing.position {
                    Some(position) => format!("^7#{position} ^8of {}", standing.of),
                    None => "^8Unranked - finish a race cleanly".to_string(),
                };
                dialog = dialog.line(position).line(format!(
                    "^2{} point(s)^7, SR ^6{}^7, ^3{} yellow(s)^7, ^3{} collision(s)",
                    standing.points,
                    format_rating(standing.safety_rating),
                    standing.yellows,
                    standing.collisions
                ));
                for (index, line) in wrap_cars(&standing.cars).into_iter().enumerate() {
                    if index == 0 {
                        dialog = dialog.line(format!("^7Cars: ^3{line}"));
                    } else {
                        dialog = dialog.line(format!("^3{line}"));
                    }
                }
            }
        }
        dialog
            .button(ui::clickable(
                "Close",
                ui::components::style::action(),
                Close,
            ))
            .build()
            .position_absolute()
            .top(60)
            .left(76)
    }
}
