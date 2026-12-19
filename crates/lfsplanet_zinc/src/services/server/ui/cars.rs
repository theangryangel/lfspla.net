//! A live, paginated guide to the active venue's vehicle variants.

use insim_extra::ui::{self, Node};

use super::dialog::{Align, Dialog, table_header, table_row};

pub(crate) const PER_PAGE: usize = 6;
pub(crate) const CLASSES_PER_PAGE: usize = 6;
const COLS: [u16; 3] = [56, 30, 28];
const WIDTH: u16 = 116;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarRow {
    pub(crate) name: String,
    pub(crate) setup: String,
    pub(crate) tyres: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarsPage {
    pub(crate) venue: String,
    pub(crate) page: usize,
    pub(crate) pages: usize,
    pub(crate) content: CarsContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassSummary {
    pub(crate) name: String,
    pub(crate) total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CarsContent {
    Classes(Vec<ClassSummary>),
    Vehicles {
        class: String,
        rows: Vec<CarRow>,
        show_back: bool,
    },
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
        CarsContent::Classes(_) => (format!("Vehicles at {}", page.venue), 96),
        CarsContent::Vehicles { class, .. } => {
            (format!("Vehicles at {} / {class}", page.venue), WIDTH)
        }
    };
    let mut dialog = Dialog::new(title).width(width);
    match &page.content {
        CarsContent::Classes(classes) => {
            if classes.is_empty() {
                dialog = dialog.line("No ZINC vehicle variants are configured for this venue.");
            } else {
                dialog = dialog.line("Select a class to view its vehicles and setup requirements.");
            }
            for class in classes {
                let vehicles = if class.total == 1 {
                    "vehicle"
                } else {
                    "vehicles"
                };
                dialog = dialog.choice(
                    format!("{} ({} {vehicles}) >", class.name, class.total),
                    map(CarsOut::Class(class.name.clone())),
                );
            }
        }
        CarsContent::Vehicles {
            rows, show_back, ..
        } => {
            dialog = dialog.child(table_header(&[
                (COLS[0], Align::Left, "Vehicle"),
                (COLS[1], Align::Left, "Minimum setup"),
                (COLS[2], Align::Left, "Tyres"),
            ]));
            for (index, row) in rows.iter().enumerate() {
                dialog = dialog.child(table_row(
                    index,
                    &[
                        (COLS[0], Align::Left, &row.name),
                        (COLS[1], Align::Left, &row.setup),
                        (COLS[2], Align::Left, &row.tyres),
                    ],
                ));
            }
            dialog = dialog
                .child(ui::container().h(1))
                .line("Set ballast, intake restriction and tyres in the garage before joining.");
            if *show_back {
                dialog = dialog.back(map(CarsOut::Back));
            }
        }
    }
    if page.pages > 1 {
        dialog = dialog.pagination(page.page, page.pages, |p| map(CarsOut::Page(p)));
    }
    dialog.close(map(CarsOut::Close)).build()
}
