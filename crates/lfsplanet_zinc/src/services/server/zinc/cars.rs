//! Build the vehicle guide from the active combo.

use insim::identifiers::ConnectionId;
use insim_extra::kitcar::Context;

use super::{
    OpenDialog, Zinc,
    driver::{OTHER_VEHICLES_CLASS, format_handicap},
};
use crate::{
    models::vehicle::vehicle_label,
    services::server::{
        rotation::ZincComboEntry,
        ui::{
            cars::{CarRow, CarsPage, PER_PAGE},
            dialog::paginate,
        },
    },
};

impl Zinc {
    pub(crate) fn cars_page(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<CarsPage> {
        let OpenDialog::Cars(requested_page) = self.dialog(ucid)? else {
            return None;
        };
        let meta = self.active_combo_meta(cx)?;
        let mut rows: Vec<CarRow> = meta.entries.iter().map(car_row).collect();
        rows.sort_by(|a, b| (&a.class, &a.name, &a.setup).cmp(&(&b.class, &b.name, &b.setup)));
        let class = rows.first().and_then(|first| {
            rows.iter()
                .all(|row| row.class == first.class)
                .then(|| first.class.clone())
        });
        let (page, pages) = paginate(rows.len(), PER_PAGE, *requested_page);
        let rows = rows
            .into_iter()
            .skip(page * PER_PAGE)
            .take(PER_PAGE)
            .collect();
        Some(CarsPage {
            venue: meta.display_name.clone(),
            class,
            page,
            pages,
            rows,
        })
    }
}

fn car_row(entry: &ZincComboEntry) -> CarRow {
    let name = vehicle_label(entry.vehicle, entry.name.as_deref());
    CarRow {
        class: entry
            .class
            .as_deref()
            .unwrap_or(OTHER_VEHICLES_CLASS)
            .to_owned(),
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
