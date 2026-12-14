//! Build the vehicle guide from the current combo and the driver's current licence.

use std::collections::{BTreeMap, HashMap, HashSet};

use insim::identifiers::ConnectionId;
use insim_extra::kitcar::Context;

use super::{
    OpenDialog, Zinc, active_combo, active_combo_meta,
    join::is_loaner_id,
    licence::{Driver, LadderEntry, OTHER_VEHICLES_CLASS, format_handicap},
};
use crate::{
    models::vehicle::vehicle_label,
    safety::format_rating,
    services::server::{
        rotation::ZincComboMeta,
        ui::{
            cars::{
                CLASSES_PER_PAGE, CarRow, CarsContent, CarsOut, CarsPage, ClassSummary, PER_PAGE,
            },
            dialog::paginate,
        },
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
    fn content<'a>(
        &self,
        mut classes: BTreeMap<&str, Vec<CarRow>>,
        other_drivers: impl FnOnce() -> HashMap<&'a str, usize>,
    ) -> (CarsContent, usize, usize) {
        if let Some((class, mut rows)) = self
            .class
            .as_deref()
            .and_then(|class| classes.remove(class).map(|rows| (class, rows)))
        {
            // Available variants first; identity/setup keep ordering stable as access changes.
            rows.sort_by(|a, b| {
                (!a.available, &a.name, &a.setup).cmp(&(!b.available, &b.name, &b.setup))
            });
            let (page, pages) = paginate(rows.len(), PER_PAGE, self.page);
            (
                CarsContent::Vehicles {
                    class: class.to_owned(),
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
            let other_drivers = other_drivers();
            let summaries = classes
                .into_iter()
                .skip(page * CLASSES_PER_PAGE)
                .take(CLASSES_PER_PAGE)
                .map(|(name, rows)| ClassSummary {
                    name: name.to_owned(),
                    available: rows.iter().filter(|row| row.available).count(),
                    total: rows.len(),
                    other_drivers: other_drivers.get(name).copied().unwrap_or(0),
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
            CarsOut::Close => {
                if matches!(self.dialog(ucid), Some(OpenDialog::Cars(_))) {
                    let _ = self.dialogs.remove(&ucid);
                }
            }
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
        let driver = *self.connected.get(&ucid)?;
        let meta = active_combo_meta(cx);
        let combo = active_combo(cx);
        let entries: Vec<_> = if let Some(meta) = meta.filter(|meta| !meta.entries.is_empty()) {
            meta.entries
                .iter()
                .map(|entry| (&entry.entry, Some(entry.zinc_vehicle_id.as_str())))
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
                .map(|(_, entry)| (entry, None))
                .collect()
        };
        let venue_sr = meta.and_then(|meta| meta.min_safety_rating);
        let loaners = meta.map_or_else(Vec::new, |meta| self.loaner_entries(driver, meta));
        let mut classes = BTreeMap::<_, Vec<_>>::new();
        for &(entry, id) in &entries {
            let sr = self.entry_min_safety_rating(entry, venue_sr);
            let is_loaner = id.is_some_and(|id| is_loaner_id(&loaners, id));
            classes
                .entry(class_name(entry))
                .or_default()
                .push(self.car_row(driver, entry, sr, is_loaner));
        }
        let (content, page, pages) = navigation.content(classes, || {
            self.other_drivers_by_class(ucid, cx, meta, &entries)
        });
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

    fn other_drivers_by_class<'a>(
        &self,
        viewer: ConnectionId,
        cx: &Context<'_>,
        meta: Option<&ZincComboMeta>,
        entries: &[(&'a LadderEntry, Option<&str>)],
    ) -> HashMap<&'a str, usize> {
        let venue_sr = meta.and_then(|meta| meta.min_safety_rating);
        let entries: Vec<_> = entries
            .iter()
            .map(|&(entry, id)| (entry, id, self.entry_min_safety_rating(entry, venue_sr)))
            .collect();
        let mut counts = HashMap::new();
        let mut eligible_classes = HashSet::new();
        for conn in cx
            .world()
            .connections()
            .filter(|conn| conn.ucid != viewer && !self.loading_drivers.contains(&conn.ucid))
        {
            let Some(&driver) = self.connected.get(&conn.ucid) else {
                continue;
            };
            let loaners = meta.map_or_else(Vec::new, |meta| self.loaner_entries(driver, meta));
            for &(entry, id, sr) in &entries {
                let class = class_name(entry);
                if !eligible_classes.contains(class)
                    && (self.car_unlocked(driver, entry, sr)
                        || id.is_some_and(|id| is_loaner_id(&loaners, id)))
                {
                    let _ = eligible_classes.insert(class);
                }
            }
            for class in eligible_classes.drain() {
                *counts.entry(class).or_default() += 1;
            }
        }
        counts
    }

    pub(super) fn car_unlocked(&self, driver: Driver, entry: &LadderEntry, sr: i16) -> bool {
        driver.safety_rating >= sr && driver.can_drive(&self.ladder, entry.vehicle, entry.handicap)
    }

    fn car_row(&self, driver: Driver, entry: &LadderEntry, sr: i16, is_loaner: bool) -> CarRow {
        let points = self.entry_min_points(entry);
        let unlocked = self.car_unlocked(driver, entry, sr);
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

fn class_name(entry: &LadderEntry) -> &str {
    entry.class.as_deref().unwrap_or(OTHER_VEHICLES_CLASS)
}
