//! A live, paginated guide to the active venue's vehicle variants.

use insim_extra::ui::{self, Node};

use super::dialog::{Align, Dialog, table_header, table_row};

pub(crate) const PER_PAGE: usize = 4;
pub(crate) const CLASSES_PER_PAGE: usize = 6;
const COLS: [u16; 5] = [50, 30, 24, 30, 18];
const WIDTH: u16 = 154;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarRow {
    pub(crate) name: String,
    pub(crate) setup: String,
    pub(crate) tyres: String,
    pub(crate) access: String,
    pub(crate) requirements: String,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarsPage {
    pub(crate) venue: String,
    pub(crate) licence: String,
    pub(crate) page: usize,
    pub(crate) pages: usize,
    pub(crate) content: CarsContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassSummary {
    pub(crate) name: String,
    pub(crate) available: usize,
    pub(crate) total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CarsContent {
    Classes(Vec<ClassSummary>),
    Vehicles { class: String, rows: Vec<CarRow> },
}

#[derive(Debug, Clone)]
pub(crate) enum CarsOut {
    Page(usize),
    Class(String),
    Back,
    Close,
}

pub(crate) fn render<M: Clone>(page: &CarsPage, map: impl Fn(CarsOut) -> M) -> Node<M> {
    let (title, width) = match &page.content {
        CarsContent::Classes(_) => ("Cars at this venue".to_owned(), 104),
        CarsContent::Vehicles { class, .. } => (format!("Cars at this venue / {class}"), WIDTH),
    };
    let mut dialog = Dialog::new(title)
        .width(width)
        .line(format!("{} - Your licence: {}", page.venue, page.licence));
    match &page.content {
        CarsContent::Classes(classes) => {
            if classes.is_empty() {
                dialog = dialog.line("No ZINC vehicle variants are configured for this venue.");
            } else {
                dialog = dialog.line("Select a class to view its vehicles and requirements.");
            }
            for class in classes {
                dialog = dialog.choice(
                    format!(
                        "{} - {} of {} available >",
                        class.name, class.available, class.total
                    ),
                    map(CarsOut::Class(class.name.clone())),
                );
            }
        }
        CarsContent::Vehicles { rows, .. } => {
            dialog = dialog.child(table_header(&[
                (COLS[0], Align::Left, "Vehicle"),
                (COLS[1], Align::Left, "Minimum setup"),
                (COLS[2], Align::Left, "Tyres"),
                (COLS[3], Align::Left, "Requirements"),
                (COLS[4], Align::Center, "Access"),
            ]));
            for (index, row) in rows.iter().enumerate() {
                let access = format!("{}{}", if row.available { "^2" } else { "^1" }, row.access);
                dialog = dialog.child(table_row(
                    index,
                    &[
                        (COLS[0], Align::Left, &row.name),
                        (COLS[1], Align::Left, &row.setup),
                        (COLS[2], Align::Left, &row.tyres),
                        (COLS[3], Align::Left, &row.requirements),
                        (COLS[4], Align::Center, &access),
                    ],
                ));
            }
            dialog = dialog
                .child(ui::container().h(1))
                .line("Set ballast, intake restriction and tyres in the garage before joining.")
                .back(map(CarsOut::Back));
        }
    }
    if page.pages > 1 {
        dialog = dialog.pagination(page.page, page.pages, |p| map(CarsOut::Page(p)));
    }
    dialog.close(map(CarsOut::Close)).build()
}
