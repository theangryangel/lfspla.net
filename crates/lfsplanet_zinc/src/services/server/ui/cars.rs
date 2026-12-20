//! A live, paginated guide to the active venue's vehicle variants.

use insim::identifiers::ConnectionId;
use insim_extra::ui::{self, Node};

use super::dialog::{Align, Dialog, table_header, table_row};
use crate::services::server::zinc::{Msg, Panel};

pub(crate) const PER_PAGE: usize = 6;
const SINGLE_CLASS_COLS: [u16; 3] = [56, 30, 28];
const SINGLE_CLASS_WIDTH: u16 = 116;
const MULTI_CLASS_COLS: [u16; 4] = [24, 44, 28, 24];
const MULTI_CLASS_WIDTH: u16 = 122;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarRow {
    pub(crate) class: String,
    pub(crate) name: String,
    pub(crate) setup: String,
    pub(crate) tyres: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarsPage {
    pub(crate) venue: String,
    /// Set when every vehicle on the active venue belongs to one class.
    pub(crate) class: Option<String>,
    pub(crate) page: usize,
    pub(crate) pages: usize,
    pub(crate) rows: Vec<CarRow>,
}

pub(crate) fn render(ucid: ConnectionId, page: &CarsPage) -> Node<Msg> {
    let (title, width) = match &page.class {
        Some(class) => (
            format!("Vehicles at {} / {class}", page.venue),
            SINGLE_CLASS_WIDTH,
        ),
        None if page.rows.is_empty() => (format!("Vehicles at {}", page.venue), 96),
        None => (format!("Vehicles at {}", page.venue), MULTI_CLASS_WIDTH),
    };
    let mut dialog = Dialog::new(title).width(width);
    if page.rows.is_empty() {
        dialog = dialog.line("No ZINC vehicle variants are configured for this venue.");
    } else if page.class.is_some() {
        dialog = dialog.child(table_header(&[
            (SINGLE_CLASS_COLS[0], Align::Left, "Vehicle"),
            (SINGLE_CLASS_COLS[1], Align::Left, "Minimum setup"),
            (SINGLE_CLASS_COLS[2], Align::Left, "Tyres"),
        ]));
        for (index, row) in page.rows.iter().enumerate() {
            dialog = dialog.child(table_row(
                index,
                &[
                    (SINGLE_CLASS_COLS[0], Align::Left, &row.name),
                    (SINGLE_CLASS_COLS[1], Align::Left, &row.setup),
                    (SINGLE_CLASS_COLS[2], Align::Left, &row.tyres),
                ],
            ));
        }
        dialog = dialog
            .child(ui::container().h(1))
            .line("Set ballast, intake restriction and tyres in the garage before joining.");
    } else {
        dialog = dialog.child(table_header(&[
            (MULTI_CLASS_COLS[0], Align::Left, "Class"),
            (MULTI_CLASS_COLS[1], Align::Left, "Vehicle"),
            (MULTI_CLASS_COLS[2], Align::Left, "Minimum setup"),
            (MULTI_CLASS_COLS[3], Align::Left, "Tyres"),
        ]));
        for (index, row) in page.rows.iter().enumerate() {
            dialog = dialog.child(table_row(
                index,
                &[
                    (MULTI_CLASS_COLS[0], Align::Left, &row.class),
                    (MULTI_CLASS_COLS[1], Align::Left, &row.name),
                    (MULTI_CLASS_COLS[2], Align::Left, &row.setup),
                    (MULTI_CLASS_COLS[3], Align::Left, &row.tyres),
                ],
            ));
        }
        dialog = dialog
            .child(ui::container().h(1))
            .line("Set ballast, intake restriction and tyres in the garage before joining.");
    }
    if page.pages > 1 {
        dialog = dialog.pagination(page.page, page.pages, |p| Msg::CarsPage(ucid, p));
    }
    dialog.close(Msg::Close(Panel::Cars, ucid)).build()
}
