//! The `!stats` card: one driver's live in-memory totals, rendered instantly.

use insim::insim::BtnStyle;
use insim_extra::ui::Node;

use super::super::zinc::driver::Driver;
use super::dialog::{Align, Dialog, table_row_styled};
use lfsplanet_zinc::safety::format_rating;

const WIDTH: u16 = 70;

pub(crate) fn render<M: Clone>(driver: Driver, on_close: M) -> Node<M> {
    let mut dialog = Dialog::new("Your stats").width(WIDTH);
    for (index, (label, value)) in [
        ("Points", driver.points.to_string()),
        ("Safety rating", format_rating(driver.safety_rating)),
        ("Yellow flags", driver.yellows.to_string()),
        ("Collisions", driver.collisions.to_string()),
    ]
    .into_iter()
    .enumerate()
    {
        dialog = dialog.child(table_row_styled(
            index,
            &[
                (28, Align::Left, label, BtnStyle::default().yellow()),
                (40, Align::Right, &value, BtnStyle::default().white()),
            ],
        ));
    }
    dialog.close(on_close).build()
}
