//! Build the vehicle guide from the active combo.

use std::collections::BTreeMap;

use insim::identifiers::ConnectionId;
use insim_extra::kitcar::Context;

use super::{
    OpenDialog, Zinc,
    licence::{OTHER_VEHICLES_CLASS, VehicleEntry, format_handicap},
};
use crate::{
    models::vehicle::vehicle_label,
    services::server::ui::{
        cars::{CLASSES_PER_PAGE, CarRow, CarsContent, CarsOut, CarsPage, ClassSummary, PER_PAGE},
        dialog::paginate,
    },
};

/// The current level and both page positions in a driver's vehicle browser.
#[derive(Debug, Default)]
pub(crate) struct CarsNavigation {
    pub(super) class: Option<String>,
    pub(super) page: usize,
    pub(super) classes_page: usize,
}

impl CarsNavigation {
    fn content(&self, mut classes: BTreeMap<&str, Vec<CarRow>>) -> (CarsContent, usize, usize) {
        let single_class = classes.len() == 1;
        let selected = if single_class {
            classes.pop_first()
        } else {
            self.class
                .as_deref()
                .and_then(|class| classes.remove(class).map(|rows| (class, rows)))
        };
        if let Some((class, mut rows)) = selected {
            rows.sort_by(|a, b| (&a.name, &a.setup).cmp(&(&b.name, &b.setup)));
            let (page, pages) = paginate(rows.len(), PER_PAGE, self.page);
            (
                CarsContent::Vehicles {
                    class: class.to_owned(),
                    rows: rows
                        .into_iter()
                        .skip(page * PER_PAGE)
                        .take(PER_PAGE)
                        .collect(),
                    show_back: !single_class,
                },
                page,
                pages,
            )
        } else {
            // If a venue change removes the selected class, return to the overview.
            let requested = if self.class.is_some() {
                self.classes_page
            } else {
                self.page
            };
            let (page, pages) = paginate(classes.len(), CLASSES_PER_PAGE, requested);
            let summaries = classes
                .into_iter()
                .skip(page * CLASSES_PER_PAGE)
                .take(CLASSES_PER_PAGE)
                .map(|(name, rows)| ClassSummary {
                    name: name.to_owned(),
                    total: rows.len(),
                })
                .collect();
            (CarsContent::Classes(summaries), page, pages)
        }
    }
}

impl Zinc {
    pub(super) fn cars_navigation(&self, ucid: ConnectionId) -> Option<&CarsNavigation> {
        let OpenDialog::Cars(navigation) = self.dialog(ucid)? else {
            return None;
        };
        Some(navigation)
    }

    pub(super) fn cars_navigate(&mut self, ucid: ConnectionId, action: CarsOut, cx: &Context<'_>) {
        match action {
            CarsOut::Close => {}
            CarsOut::Back => {
                if let Some(OpenDialog::Cars(slot)) = self.dialogs.get_mut(&ucid) {
                    slot.class = None;
                    slot.page = slot.classes_page;
                }
            }
            CarsOut::Page(page) => {
                let Some(current) = self.cars_page(ucid, cx) else {
                    return;
                };
                if let Some(OpenDialog::Cars(slot)) = self.dialogs.get_mut(&ucid) {
                    if matches!(current.content, CarsContent::Classes(_)) {
                        slot.class = None;
                    }
                    slot.page = page;
                }
            }
            CarsOut::Class(class) => {
                let Some(current) = self.cars_page(ucid, cx) else {
                    return;
                };
                if let Some(OpenDialog::Cars(slot)) = self.dialogs.get_mut(&ucid) {
                    slot.classes_page = current.page;
                    slot.class = Some(class);
                    slot.page = 0;
                }
            }
        }
    }

    pub(crate) fn cars_page(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<CarsPage> {
        let navigation = self.cars_navigation(ucid)?;
        let meta = self.active_combo_meta(cx)?;
        let mut classes = BTreeMap::<_, Vec<_>>::new();
        for entry in &meta.entries {
            classes
                .entry(class_name(&entry.entry))
                .or_default()
                .push(car_row(&entry.entry));
        }
        let (content, page, pages) = navigation.content(classes);
        Some(CarsPage {
            venue: meta.display_name.clone(),
            page,
            pages,
            content,
        })
    }
}

fn car_row(entry: &VehicleEntry) -> CarRow {
    let name = vehicle_label(entry.vehicle, entry.name.as_deref());
    CarRow {
        name,
        setup: format_handicap(entry.handicap).map_or_else(
            || "Unrestricted setup".into(),
            |label| format!("At least {label}"),
        ),
        tyres: if entry.tyres.is_empty() {
            "Any tyres".into()
        } else {
            entry.tyres.names().join(", ")
        },
    }
}

fn class_name(entry: &VehicleEntry) -> &str {
    entry.class.as_deref().unwrap_or(OTHER_VEHICLES_CLASS)
}
