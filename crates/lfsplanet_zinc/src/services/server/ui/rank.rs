//! The `!rank` card: one driver's standing, loaded on demand when opened.

use insim::insim::BtnStyle;
use insim_extra::ui::{Component, Effects, Node, Ui};

use super::super::zinc::licence::{Driver, Ladder};
use super::dialog::{
    Align, Dialog, inner_width, paginate, table_header, table_row, table_row_styled,
};
use crate::safety::format_rating;

const WIDTH: u16 = 78;
const CARS_PER_PAGE: usize = 8;
const CLASSES_PER_PAGE: usize = 6;

/// Where a driver stands among everyone with a recorded race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) position: Option<usize>,
    pub(crate) of: usize,
    pub(crate) points: u32,
    pub(crate) yellows: u32,
    pub(crate) collisions: u32,
    pub(crate) safety_rating: i16,
    pub(crate) next_unlock: String,
    pub(crate) classes: Vec<(String, Vec<String>)>,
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
    Page(usize),
    Class(usize),
    Back,
}

#[derive(Debug, Default)]
pub(crate) struct RankCard {
    page: usize,
    class: Option<usize>,
    class_page: usize,
}

impl Component for RankCard {
    type Msg = RankMsg;
    type Out = ();
    type Props<'a> = &'a RankView;

    fn update(&mut self, msg: RankMsg) -> Effects<RankMsg> {
        match msg {
            RankMsg::Close => Effects::new().emit(()),
            RankMsg::Page(page) => {
                self.page = page;
                Effects::none()
            }
            RankMsg::Class(class) => {
                self.class = Some(class);
                self.class_page = self.page;
                self.page = 0;
                Effects::none()
            }
            RankMsg::Back => {
                self.class = None;
                self.page = self.class_page;
                Effects::none()
            }
        }
    }

    fn render(&self, view: &RankView, _: &mut Ui<'_, RankMsg>) -> Node<RankMsg> {
        let mut dialog = Dialog::new("Your rank and stats");
        match view {
            RankView::Loading => {
                dialog = dialog.line("Loading...");
            }
            RankView::Error => {
                dialog = dialog.line("Could not load your rank right now. Please try again.");
            }
            RankView::Loaded(standing) => {
                if let Some((name, vehicles)) =
                    self.class.and_then(|index| standing.classes.get(index))
                {
                    let inner = inner_width(WIDTH);
                    dialog = Dialog::new(format!("Unlocked cars / {name}"))
                        .width(WIDTH)
                        .child(table_header(&[(inner, Align::Left, "Vehicle")]));
                    let (page, pages) = paginate(vehicles.len(), CARS_PER_PAGE, self.page);
                    for (index, vehicle) in vehicles
                        .iter()
                        .skip(page * CARS_PER_PAGE)
                        .take(CARS_PER_PAGE)
                        .enumerate()
                    {
                        dialog = dialog.child(table_row(index, &[(inner, Align::Left, vehicle)]));
                    }
                    if pages > 1 {
                        dialog = dialog.pagination(page, pages, RankMsg::Page);
                    }
                    dialog = dialog.back(RankMsg::Back);
                } else {
                    dialog = dialog.width(WIDTH);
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
                    dialog = dialog.line(&standing.next_unlock);
                    dialog = dialog.line("Unlocked classes - select to view vehicles");
                    let (page, pages) =
                        paginate(standing.classes.len(), CLASSES_PER_PAGE, self.page);
                    if standing.classes.is_empty() {
                        dialog = dialog.line("No vehicles unlocked yet.");
                    }
                    for (index, (name, vehicles)) in standing
                        .classes
                        .iter()
                        .enumerate()
                        .skip(page * CLASSES_PER_PAGE)
                        .take(CLASSES_PER_PAGE)
                    {
                        dialog = dialog.choice(
                            format!("{name} ({} vehicles) >", vehicles.len()),
                            RankMsg::Class(index),
                        );
                    }
                    if pages > 1 {
                        dialog = dialog.pagination(page, pages, RankMsg::Page);
                    }
                }
            }
        }
        dialog.close(RankMsg::Close).build()
    }
}

/// The next rung's cars.
pub(crate) fn next_unlock(ladder: &Ladder, driver: &Driver) -> String {
    match driver.next_rung(ladder) {
        Some(rung) => {
            let cars: Vec<String> = rung
                .vehicles
                .iter()
                .map(|entry| {
                    match entry
                        .min_safety_rating
                        .filter(|&min| driver.safety_rating < min)
                    {
                        Some(min) => format!("{entry} (SR {})", crate::safety::format_rating(min)),
                        None => entry.to_string(),
                    }
                })
                .collect();
            let needed = rung.points_required.saturating_sub(driver.points);
            if needed <= 1 {
                format!("^8Next point: ^3{}", cars.join("; "))
            } else {
                format!("^8In {needed} points: ^3{}", cars.join("; "))
            }
        }
        None => "^2All points requirements met".to_string(),
    }
}
