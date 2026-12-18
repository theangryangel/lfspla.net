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
    director::DirectorPhase,
    kitcar::Context,
    ui::{self, Node, Ui},
    world::game::SessionKind,
};

use super::super::{
    rotation::ZincCombo,
    zinc::{
        GarageStep, Msg, Zinc,
        licence::{Driver, Ladder},
    },
};
use super::{BUTTON_HEIGHT, dialog::text_capacity, prompts};
use crate::{models::vehicle::vehicle_label, safety::format_rating};

/// Space reserved on the far top-right for LFS's native lap/position counter.
pub(crate) const RIGHT_INSET: u16 = 25;
pub(crate) const WIDTH: u16 = 38;
/// Right margin when no native lap/position counter is shown (lobby & garage).
pub(crate) const GARAGE_RIGHT_INSET: u16 = 2;
pub(crate) const VENUE_WIDTH: u16 = 34;
pub(crate) const LOBBY_CARS_WIDTH: u16 = 30;
pub(crate) const LOBBY_GAP: u16 = 1;
pub(crate) const GARAGE_WIDTH: u16 = 90;
pub(crate) const GARAGE_COUNTDOWN_WIDTH: u16 = 34;
const NAV_BUTTON_WIDTH: u16 = 6;
/// Seconds between rotating slides.
pub(crate) const ROTATE_SECS: u64 = 10;

/// View model for the always-on garage / car-select topbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GarageBar {
    pub(crate) venue: String,
    pub(crate) text: String,
    pub(crate) variant_count: usize,
}

pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    if let Some(bar) = zinc.garage_bar(ucid, cx) {
        let countdown = prompts::garage_countdown(zinc, cx, ui);
        return garage_bar_view(ucid, bar, countdown);
    }
    let in_lobby = cx.world().session().is_none();
    let right = if in_lobby {
        GARAGE_RIGHT_INSET
    } else {
        RIGHT_INSET
    };
    if zinc.ui_preview(ucid) {
        return button("^7Race 1/3 ^8| ^21234 pts ^8| ^7SR 2.50".to_owned(), right);
    }

    let driver = zinc.driver(ucid);
    let primary = format!(
        "{} ^8| ^2{} pt{} ^8| ^7SR {}",
        session_label(cx),
        driver.points,
        plural(driver.points),
        format_rating(driver.safety_rating),
    );
    let secondary = secondary_items(zinc, &driver);
    let text = pick_slide(&primary, &secondary, zinc, cx, ui);
    if in_lobby
        && matches!(cx.director().phase, DirectorPhase::Ready { .. })
        && !zinc.is_setting_up(cx)
    {
        let venue = zinc.active_combo(cx).map(ZincCombo::display_name);
        lobby_bar(ucid, venue, text)
    } else {
        button(text, right)
    }
}

fn button(text: String, right: u16) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    // Passive text leaves mouse steering unobstructed.
    ui::text(text, style)
        .position_fixed()
        .top(0)
        .right(right)
        .w(WIDTH)
        .h(BUTTON_HEIGHT)
}

fn venue_pill(venue: &str) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    let label = format!("^7{}", fit_chars(venue, text_capacity(VENUE_WIDTH)));
    ui::text(label, style)
        .key("topbar-venue")
        .w(VENUE_WIDTH)
        .h(BUTTON_HEIGHT)
        .flex_shrink(0)
}

fn lobby_bar(ucid: ConnectionId, venue: Option<&str>, status: String) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    let mut items = Vec::new();
    if let Some(venue) = venue {
        items.push(venue_pill(venue));
    }
    items.push(
        ui::clickable("^3Show available vehicles", style, Msg::ToggleCars(ucid))
            .key("lobby-cars")
            .w(LOBBY_CARS_WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0),
    );
    items.push(
        ui::text(status, style)
            .key("topbar-status")
            .w(WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0),
    );
    ui::row(items)
        .gap(LOBBY_GAP)
        .position_fixed()
        .top(0)
        .right(GARAGE_RIGHT_INSET)
        .h(BUTTON_HEIGHT)
}

fn garage_bar_view(ucid: ConnectionId, bar: GarageBar, countdown: Option<String>) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    let mut items = Vec::new();
    if let Some(text) = countdown {
        items.push(
            ui::text(text, style)
                .key("garage-countdown")
                .w(GARAGE_COUNTDOWN_WIDTH)
                .h(BUTTON_HEIGHT)
                .flex_shrink(0),
        );
    }
    items.push(venue_pill(&bar.venue));
    items.push(garage_button(ucid, bar));
    ui::row(items)
        .always_on()
        .gap(1)
        .position_fixed()
        .top(0)
        .right(GARAGE_RIGHT_INSET)
        .h(BUTTON_HEIGHT)
}

fn garage_button(ucid: ConnectionId, bar: GarageBar) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    if bar.variant_count > 1 {
        ui::row([
            ui::clickable("<", style, Msg::GarageVariant(ucid, GarageStep::Prev))
                .key("garage-prev")
                .w(NAV_BUTTON_WIDTH)
                .h(BUTTON_HEIGHT)
                .flex_shrink(0),
            ui::text(bar.text, style)
                .key("garage-text")
                .flex_grow(1)
                .h(BUTTON_HEIGHT),
            ui::clickable(">", style, Msg::GarageVariant(ucid, GarageStep::Next))
                .key("garage-next")
                .w(NAV_BUTTON_WIDTH)
                .h(BUTTON_HEIGHT)
                .flex_shrink(0),
        ])
        .gap(1)
        .w(GARAGE_WIDTH)
        .h(BUTTON_HEIGHT)
        .flex_shrink(0)
    } else {
        ui::text(bar.text, style)
            .key("garage-text")
            .w(GARAGE_WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0)
    }
}

fn session_label(cx: &Context<'_>) -> String {
    let director = cx.director();
    if !matches!(director.phase, DirectorPhase::Practice { .. })
        && let Some((done, of)) = director.rounds
    {
        return format!("^7Race {}/{of}", (done + 1).min(of));
    }
    match cx.world().session() {
        None => "^7Lobby".to_owned(),
        Some(SessionKind::Race { .. }) => "^7Race".to_owned(),
        Some(_) => "^7Practice".to_owned(),
    }
}

fn secondary_items(zinc: &Zinc, driver: &Driver) -> [String; 3] {
    let capacity = text_capacity(WIDTH);
    [
        next_unlock_summary(zinc.ladder(), driver, capacity),
        "^8Type ^3!help ^8for commands".to_owned(),
        "^8Visit ^7lfspla^3.net".to_owned(),
    ]
}

/// Interleave `status` on every even step and `secondary` items on odd steps
/// so status is always shown first and half of the time overall.
fn pick_slide(
    status: &str,
    secondary: &[String; 3],
    zinc: &Zinc,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> String {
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
    let prefix = format!("Next (+{needed}pts): ");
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
