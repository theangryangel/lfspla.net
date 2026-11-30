//! A live, paginated guide to the active venue's vehicle variants.

use insim_extra::ui::Node;

use super::dialog::{Dialog, secondary_style, table_row, text_style};

pub(crate) const PER_PAGE: usize = 4;
pub(crate) const CLASSES_PER_PAGE: usize = 6;
const WIDTH: u16 = 160;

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
        .line(format!("{} · Your licence: {}", page.venue, page.licence));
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
            dialog = dialog.child(table_row(
                &[
                    (32, "Vehicle"),
                    (30, "Minimum setup"),
                    (26, "Tyres"),
                    (48, "Requirements"),
                    (16, "Access"),
                ],
                secondary_style(),
            ));
            for row in rows {
                let access = format!("{}{}", if row.available { "^2" } else { "^1" }, row.access);
                dialog = dialog.child(table_row(
                    &[
                        (32, &row.name),
                        (30, &row.setup),
                        (26, &row.tyres),
                        (48, &row.requirements),
                        (16, &access),
                    ],
                    text_style(),
                ));
            }
            dialog = dialog
                .line("Set ballast, intake restriction and tyres in the garage before joining.")
                .button("Back", map(CarsOut::Back));
        }
    }
    if page.pages > 1 {
        dialog = dialog.pagination(page.page, page.pages, |p| map(CarsOut::Page(p)));
    }
    dialog.button("Close", map(CarsOut::Close)).build()
}
