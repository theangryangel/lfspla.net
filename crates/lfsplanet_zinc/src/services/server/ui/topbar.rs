//! Compact top-right status strip with a slowly rotating marquee slot.
//!
//! Pinned to the top edge with a 25-unit right margin so LFS's native
//! lap/position counter stays unobstructed while leaving the left half of the
//! screen clear for chat.

use std::time::Duration;

use insim::identifiers::ConnectionId;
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
const RACE_WIDTH: u16 = 14;
const POINTS_WIDTH: u16 = 14;
const MARQUEE_WIDTH: u16 = 36;
pub(crate) const WIDTH: u16 = RACE_WIDTH + POINTS_WIDTH + MARQUEE_WIDTH;
pub(crate) const LEFT_INSET: u16 = 200 - RIGHT_INSET - WIDTH;
/// Seconds between rotating marquee items.
pub(crate) const ROTATE_SECS: u64 = 10;

pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    if zinc.ui_preview(ucid) {
        return bar(
            "^7Race 1/3".to_owned(),
            "^21234 pts".to_owned(),
            "^8Next (+40): ^3XRG +2".to_owned(),
        );
    }

    let driver = zinc.driver(ucid);
    let race = session_label(cx);
    let points = format!("^2{} pt{}", driver.points, plural(driver.points));
    let items = marquee_items(zinc.ladder(), &driver, cx);
    let marquee = pick_marquee(&items, zinc, cx, ui);
    bar(race, points, marquee)
}

fn bar(race: String, points: String, marquee: String) -> Node<Msg> {
    let style = ui::components::style::panel();
    // Passive text leaves mouse steering unobstructed.
    ui::row([
        ui::text(race, style).w(RACE_WIDTH).h(BUTTON_HEIGHT),
        ui::text(points, style).w(POINTS_WIDTH).h(BUTTON_HEIGHT),
        ui::text(marquee, style).w(MARQUEE_WIDTH).h(BUTTON_HEIGHT),
    ])
    .position_fixed()
    .top(0)
    .left(LEFT_INSET)
    .w(WIDTH)
}

fn session_label(cx: &Context<'_>) -> String {
    if let Some(director) = cx.director() {
        if director.loading {
            return "^3Loading".to_owned();
        }
        if director.warmup_ends_at.is_some() {
            return "^7Practice".to_owned();
        }
        if let Some((done, of)) = director.races {
            return format!("^7Race {}/{of}", (done + 1).min(of));
        }
    }
    match cx.world().session() {
        None => "^7Lobby".to_owned(),
        Some(SessionKind::Race { .. }) => "^7Race".to_owned(),
        Some(_) => "^7Practice".to_owned(),
    }
}

fn marquee_items(ladder: &Ladder, driver: &Driver, cx: &Context<'_>) -> Vec<String> {
    let capacity = text_capacity(MARQUEE_WIDTH);
    let mut items = vec![
        next_unlock_summary(ladder, driver, capacity),
        format!("^8SR ^7{}  ^8|  !rank", format_rating(driver.safety_rating)),
        "^8!cars  !rank  !help".to_owned(),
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

fn pick_marquee(items: &[String], zinc: &Zinc, cx: &Context<'_>, ui: &mut Ui<'_, Msg>) -> String {
    if items.is_empty() {
        return String::new();
    }
    if items.len() == 1 {
        return items[0].clone();
    }
    let epoch = zinc.ui_epoch().unwrap_or_else(|| cx.now());
    let elapsed = cx.now().saturating_duration_since(epoch).as_secs();
    let step = elapsed / ROTATE_SECS;
    let index = usize::try_from(step).unwrap_or(0) % items.len();
    ui.redraw_at(epoch + Duration::from_secs((step + 1) * ROTATE_SECS));
    items[index].clone()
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
