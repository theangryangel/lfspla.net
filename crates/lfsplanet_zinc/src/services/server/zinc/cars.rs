//! Build the vehicle guide from the current combo and the driver's current licence.

use std::collections::BTreeMap;

use insim::identifiers::ConnectionId;
use insim_extra::kitcar::Context;

use super::{
    Zinc, active_combo, active_combo_meta,
    join::is_loaner_id,
    licence::{Driver, LadderEntry, OTHER_VEHICLES_CLASS, format_handicap},
};
use crate::{
    models::vehicle::vehicle_label,
    safety::format_rating,
    services::server::ui::{
        cars::{CLASSES_PER_PAGE, CarRow, CarsContent, CarsOut, CarsPage, ClassSummary, PER_PAGE},
        dialog::paginate,
    },
};

/// The current level and both page positions in a driver's vehicle browser.
#[derive(Debug, Default)]
pub(super) struct CarsNavigation {
    pub(super) class: Option<String>,
    pub(super) page: usize,
    pub(super) classes_page: usize,
}

impl CarsNavigation {
    fn content(&self, mut classes: BTreeMap<String, Vec<CarRow>>) -> (CarsContent, usize, usize) {
        if let Some((class, mut rows)) = self
            .class
            .as_ref()
            .and_then(|class| classes.remove(class).map(|rows| (class, rows)))
        {
            // Available variants first; identity/setup keep ordering stable as access changes.
            rows.sort_by(|a, b| {
                (!a.available, &a.name, &a.setup).cmp(&(!b.available, &b.name, &b.setup))
            });
            let (page, pages) = paginate(rows.len(), PER_PAGE, self.page);
            (
                CarsContent::Vehicles {
                    class: class.clone(),
                    rows: rows
                        .into_iter()
                        .skip(page * PER_PAGE)
                        .take(PER_PAGE)
                        .collect(),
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
                    name,
                    available: rows.iter().filter(|row| row.available).count(),
                    total: rows.len(),
                })
                .collect();
            (CarsContent::Classes(summaries), page, pages)
        }
    }
}

impl Zinc {
    pub(super) fn cars_navigate(&mut self, ucid: ConnectionId, action: CarsOut, cx: &Context<'_>) {
        match action {
            CarsOut::Close => {
                let _ = self.cars_open.remove(&ucid);
            }
            CarsOut::Back => {
                if let Some(slot) = self.cars_open.get_mut(&ucid) {
                    slot.class = None;
                    slot.page = slot.classes_page;
                }
            }
            CarsOut::Page(page) => {
                let Some(current) = self.cars_page(ucid, cx) else {
                    return;
                };
                if let Some(slot) = self.cars_open.get_mut(&ucid) {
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
                if let Some(slot) = self.cars_open.get_mut(&ucid) {
                    slot.classes_page = current.page;
                    slot.class = Some(class);
                    slot.page = 0;
                }
            }
        }
    }

    pub(crate) fn cars_page(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<CarsPage> {
        let navigation = self.cars_open.get(&ucid)?;
        let driver = *self.connected.get(&ucid)?;
        let meta = active_combo_meta(cx);
        let combo = active_combo(cx);
        let rows: Vec<_> = if let Some(meta) = meta.filter(|meta| !meta.entries.is_empty()) {
            let loaners = self.loaner_entries(driver, meta);
            meta.entries
                .iter()
                .map(|entry| {
                    let is_loaner = is_loaner_id(&loaners, &entry.zinc_vehicle_id);
                    (
                        entry.class().unwrap_or(OTHER_VEHICLES_CLASS).to_owned(),
                        self.car_row(driver, &entry.entry, meta.min_safety_rating, is_loaner),
                    )
                })
                .collect()
        } else {
            self.ladder
                .entries()
                .filter(|(_, entry)| {
                    combo.is_none_or(|combo| {
                        combo.vehicles.is_empty()
                            || combo
                                .vehicles
                                .iter()
                                .any(|allowed| allowed.vehicle == entry.vehicle)
                    })
                })
                .map(|(_, entry)| {
                    (
                        entry
                            .class
                            .as_deref()
                            .unwrap_or(OTHER_VEHICLES_CLASS)
                            .to_owned(),
                        self.car_row(
                            driver,
                            entry,
                            meta.and_then(|meta| meta.min_safety_rating),
                            false,
                        ),
                    )
                })
                .collect()
        };
        let mut classes: BTreeMap<String, Vec<CarRow>> = BTreeMap::new();
        for (class, row) in rows {
            classes.entry(class).or_default().push(row);
        }
        let (content, page, pages) = navigation.content(classes);
        Some(CarsPage {
            venue: combo.map_or_else(
                || {
                    cx.world()
                        .track()
                        .map_or_else(|| "Current venue".into(), |track| track.to_string())
                },
                insim_extra::kitcar::director::Combo::display_name,
            ),
            licence: format!(
                "{} pts, SR {}",
                driver.points,
                format_rating(driver.safety_rating)
            ),
            page,
            pages,
            content,
        })
    }

    fn car_row(
        &self,
        driver: Driver,
        entry: &LadderEntry,
        venue_sr: Option<i16>,
        is_loaner: bool,
    ) -> CarRow {
        let points = self.entry_min_points(entry);
        let sr = self.entry_min_safety_rating(entry, venue_sr);
        let unlocked = driver.can_drive(&self.ladder, entry.vehicle, entry.handicap)
            && driver.safety_rating >= sr;
        let available = unlocked || is_loaner;
        let mut requirements = Vec::new();
        if let Some(points) = points {
            let remaining = points.saturating_sub(driver.points);
            requirements.push(if remaining > 0 {
                format!("{points} pts ({remaining} more)")
            } else {
                format!("{points} pts")
            });
        }
        if sr > 0 {
            requirements.push(format!("SR {}", format_rating(sr)));
        }
        let status = if unlocked {
            "Available"
        } else if is_loaner {
            "Loaner"
        } else {
            "Locked"
        };
        let name = vehicle_label(entry.vehicle, entry.name.as_deref());
        let tyres = self.ladder.effective_tyres(entry);
        CarRow {
            name,
            setup: format_handicap(entry.handicap).map_or_else(
                || "Unrestricted setup".into(),
                |label| format!("At least {label}"),
            ),
            tyres: if tyres.is_empty() {
                "Any tyres".into()
            } else {
                tyres.names().join(", ")
            },
            access: status.into(),
            requirements: if requirements.is_empty() {
                "None".into()
            } else {
                requirements.join(", ")
            },
            available,
        }
    }
}
