//! Build the vehicle guide from the active combo.

use insim::identifiers::ConnectionId;
use insim_extra::kitcar::Context;

use super::{OpenDialog, Zinc};
use crate::services::server::ui::cars::{CarsPage, build_page};

impl Zinc {
    pub(crate) fn cars_page(&self, ucid: ConnectionId, cx: &Context<'_>) -> Option<CarsPage> {
        let OpenDialog::Cars(requested_page) = self.dialog(ucid)? else {
            return None;
        };
        let meta = self.active_combo_meta(cx)?;
        Some(build_page(meta, *requested_page))
    }
}
