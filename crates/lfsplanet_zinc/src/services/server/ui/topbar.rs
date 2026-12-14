//! Compact top-right rotating status button.
//!
//! Pinned to the top edge with a 25-unit right margin so LFS's native
//! lap/position counter stays unobstructed while keeping clear of both chat
//! on the left and the virtual mirror in the top-center. Uses the same
//! light-grey panel style as the lower-left prompts and dialogs.
//!
//! Transitional states (loading a track, practice/restart countdowns) live in
//! the lower-left prompts panel rather than here.

use std::time::Duration;

use insim::{identifiers::ConnectionId, insim::BtnStyle};
use insim_extra::{
    kitcar::{Context, director::Combo},
    ui::{self, Node, Ui},
    world::game::SessionKind,
};

use super::super::zinc::{
    Msg, Zinc,
    licence::{Driver, Ladder},
};
use super::{BUTTON_HEIGHT, dialog::text_capacity};
use crate::{models::vehicle::vehicle_label, safety::format_rating};

/// Space reserved on the far top-right for LFS's native lap/position counter.
pub(crate) const RIGHT_INSET: u16 = 25;
pub(crate) const WIDTH: u16 = 38;
pub(crate) const LEFT_INSET: u16 = 200 - RIGHT_INSET - WIDTH;
/// Seconds between rotating slides.
pub(crate) const ROTATE_SECS: u64 = 10;

pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    if zinc.ui_preview(ucid) {
        return button("^7Race 1/3 ^8| ^21234 pts ^8| ^7SR 2.50".to_owned());
    }

    let driver = zinc.driver(ucid);
    let primary = format!(
        "{} ^8| ^2{} pt{} ^8| ^7SR {}",
        session_label(cx),
        driver.points,
        plural(driver.points),
        format_rating(driver.safety_rating),
    );
    let secondary = secondary_items(zinc.ladder(), &driver, cx);
    let text = pick_slide(&primary, &secondary, zinc, cx, ui);
    button(text)
}

fn button(text: String) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    // Passive text leaves mouse steering unobstructed.
    ui::text(text, style)
        .position_fixed()
        .top(0)
        .left(LEFT_INSET)
        .w(WIDTH)
        .h(BUTTON_HEIGHT)
}

fn session_label(cx: &Context<'_>) -> String {
    if let Some(director) = cx.director()
        && director.warmup_ends_at.is_none()
        && let Some((done, of)) = director.races
    {
        return format!("^7Race {}/{of}", (done + 1).min(of));
    }
    match cx.world().session() {
        None => "^7Lobby".to_owned(),
        Some(SessionKind::Race { .. }) => "^7Race".to_owned(),
        Some(_) => "^7Practice".to_owned(),
    }
}

fn secondary_items(ladder: &Ladder, driver: &Driver, cx: &Context<'_>) -> Vec<String> {
    let capacity = text_capacity(WIDTH);
    let mut items = vec![
        next_unlock_summary(ladder, driver, capacity),
        "^8Type ^3!help ^8for commands".to_owned(),
        "^8Visit ^7lfspla^3.net".to_owned(),
    ];
    if let Some(director) = cx.director() {
        let last_race = director.races.is_some_and(|(done, of)| done + 1 >= of);
        let track = director.combo.map(|combo| combo.track);
        if last_race
            && let Some(next) = director
                .next
                .filter(|next| Some(next.track) != track)
                .map(Combo::display_name)
        {
            items.push(format!(
                "^3Next: {}",
                fit_chars(&next, capacity.saturating_sub(6))
            ));
        }
    }
    items
}

/// Interleave `status` on every even step and `secondary` items on odd steps
/// so status is always shown first and half of the time overall.
fn pick_slide(
    status: &str,
    secondary: &[String],
    zinc: &Zinc,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> String {
    if secondary.is_empty() {
        return status.to_owned();
    }
    let epoch = zinc.ui_epoch().unwrap_or_else(|| cx.now());
    let elapsed = cx.now().saturating_duration_since(epoch).as_secs();
    let step = elapsed / ROTATE_SECS;
    ui.redraw_at(epoch + Duration::from_secs((step + 1) * ROTATE_SECS));
    if step.is_multiple_of(2) {
        status.to_owned()
    } else {
        let index = usize::try_from(step / 2).unwrap_or(0) % secondary.len();
        secondary[index].clone()
    }
}

fn next_unlock_summary(ladder: &Ladder, driver: &Driver, capacity: usize) -> String {
    let Some(rung) = driver.next_rung(ladder) else {
        return "^2All cars unlocked".to_owned();
    };
    let needed = rung.points_required.saturating_sub(driver.points);
    let prefix = format!("Next (+{needed}): ");
    let suffix = if rung.vehicles.len() > 1 {
        format!(" +{}", rung.vehicles.len() - 1)
    } else {
        String::new()
    };
    let car = rung.vehicles.first().map_or_else(
        || "next car".to_owned(),
        |entry| vehicle_label(entry.vehicle, entry.name.as_deref()),
    );
    let budget = capacity.saturating_sub(prefix.len() + suffix.len());
    format!("^8{prefix}^3{}{suffix}", fit_chars(&car, budget))
}

fn fit_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let truncated: String = text.chars().take(max_chars - 3).collect();
    format!("{truncated}...")
}

fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
}
