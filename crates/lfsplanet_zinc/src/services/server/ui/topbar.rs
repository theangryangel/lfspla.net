//! Compact top-right rotating status button.
//!
//! Pinned to the top edge with a 25-unit right margin so LFS's native
//! lap/position counter stays unobstructed while keeping clear of both chat
//! on the left and the virtual mirror in the top-center. Uses the same
//! light-grey panel style as the lower-left prompts and dialogs.
//!
//! Transitional states (loading a track, practice/restart countdowns) live in
//! the lower-left prompts panel rather than here.

use std::{collections::HashMap, time::Duration};

use insim::{
    core::vehicle::Vehicle,
    identifiers::ConnectionId,
    insim::{BtnStyle, Cim, CimMode, Slc},
};
use insim_extra::{
    director::DirectorPhase,
    kitcar::Context,
    ui::{self, Node, Ui},
    world::game::SessionKind,
};

use super::super::{
    rotation::{ZincCombo, ZincComboEntry, ZincComboMeta},
    zinc::{
        Msg, Zinc,
        driver::{MTC_MAX_BYTES, fit_chat, format_handicap},
    },
};
use super::{BUTTON_HEIGHT, dialog::text_capacity, prompts};
use crate::safety::format_rating;

/// Space reserved on the far top-right for LFS's native lap/position counter.
pub(crate) const RIGHT_INSET: u16 = 25;
pub(crate) const WIDTH: u16 = 38;
/// Right margin when no native lap/position counter is shown (lobby & garage).
pub(crate) const GARAGE_RIGHT_INSET: u16 = 2;
pub(crate) const VENUE_WIDTH: u16 = 34;
pub(crate) const LOBBY_GAP: u16 = 1;
pub(crate) const GARAGE_WIDTH: u16 = 90;
pub(crate) const GARAGE_COUNTDOWN_WIDTH: u16 = 34;
const NAV_BUTTON_WIDTH: u16 = 6;
/// Seconds between rotating slides.
pub(crate) const ROTATE_SECS: u64 = 10;

/// Direction to cycle through allowed variants of a car in the garage topbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GarageStep {
    Prev,
    Next,
}

/// View model for the always-on garage / car-select topbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GarageBar {
    pub(crate) venue: String,
    pub(crate) text: String,
    pub(crate) variant_count: usize,
}

/// Per-connection garage / car-select topbar state, shared across `Zinc` and
/// special event services.
#[derive(Debug, Default)]
pub(crate) struct GarageUi {
    variants: HashMap<ConnectionId, usize>,
}

impl GarageUi {
    pub(crate) fn on_cim(&mut self, cim: &Cim) {
        if cim.ucid == ConnectionId::LOCAL {
            return;
        }
        match cim.mode {
            CimMode::Garage(_) | CimMode::CarSelect => {
                let _ = self.variants.entry(cim.ucid).or_default();
            }
            _ => {
                let _ = self.variants.remove(&cim.ucid);
            }
        }
    }

    pub(crate) fn on_slc(&mut self, slc: &Slc) {
        if slc.ucid != ConnectionId::LOCAL
            && let Some(slot) = self.variants.get_mut(&slc.ucid)
        {
            *slot = 0;
        }
    }

    pub(crate) fn remove(&mut self, ucid: ConnectionId) {
        let _ = self.variants.remove(&ucid);
    }

    pub(crate) fn reset_all(&mut self) {
        for variant in self.variants.values_mut() {
            *variant = 0;
        }
    }

    pub(crate) fn bar(
        &self,
        ucid: ConnectionId,
        meta: &ZincComboMeta,
        cx: &Context<'_>,
    ) -> Option<GarageBar> {
        let &index = self.variants.get(&ucid)?;
        let venue = meta.display_name.clone();
        let Some(car) = selected_vehicle(cx, ucid) else {
            return Some(GarageBar {
                venue,
                text: "^8Select a car to see required setup".into(),
                variant_count: 0,
            });
        };
        match vehicle_variants(car, meta) {
            Ok(variants) => {
                let total = variants.len();
                let clamped = index % total;
                Some(GarageBar {
                    venue,
                    text: format_garage_variant(variants[clamped], clamped, total),
                    variant_count: total,
                })
            }
            Err(text) => Some(GarageBar {
                venue,
                text,
                variant_count: 0,
            }),
        }
    }

    pub(crate) fn variant_count(
        ucid: ConnectionId,
        meta: &ZincComboMeta,
        cx: &Context<'_>,
    ) -> usize {
        let Some(car) = selected_vehicle(cx, ucid) else {
            return 0;
        };
        vehicle_variants(car, meta).map_or(0, |variants| variants.len())
    }

    pub(crate) fn step_count(&mut self, ucid: ConnectionId, step: GarageStep, total: usize) {
        if total <= 1 {
            return;
        }
        if let Some(slot) = self.variants.get_mut(&ucid) {
            let current = *slot % total;
            *slot = match step {
                GarageStep::Prev => (current + total - 1) % total,
                GarageStep::Next => (current + 1) % total,
            };
        }
    }

    pub(crate) fn step(
        &mut self,
        ucid: ConnectionId,
        step: GarageStep,
        meta: &ZincComboMeta,
        cx: &Context<'_>,
    ) {
        if !self.variants.contains_key(&ucid) {
            return;
        }
        let total = Self::variant_count(ucid, meta, cx);
        self.step_count(ucid, step, total);
    }
}

fn selected_vehicle(cx: &Context<'_>, ucid: ConnectionId) -> Option<Vehicle> {
    cx.world()
        .connection(ucid)?
        .selected_vehicle
        .filter(|&car| car != Vehicle::Unknown)
}

fn vehicle_variants<'a>(
    car: Vehicle,
    meta: &'a ZincComboMeta,
) -> Result<Vec<&'a ZincComboEntry>, String> {
    let mut variants: Vec<&'a ZincComboEntry> =
        meta.entries.iter().filter(|e| e.vehicle == car).collect();
    if variants.is_empty() {
        return Err(format!("^1{car} is not allowed on this venue"));
    }
    variants.sort_by_key(|entry| (entry.handicap.intake_restriction, entry.handicap.mass));
    Ok(variants)
}

fn format_garage_variant(entry: &ZincComboEntry, index: usize, total: usize) -> String {
    let setup = format_handicap(entry.handicap).unwrap_or_else(|| "Unrestricted".into());
    let tyres = if entry.tyres.is_empty() {
        String::new()
    } else {
        format!(" ^8| ^7Tyres: ^3{}", entry.tyres.names().join(", "))
    };
    let counter = if total > 1 {
        format!(" ^8({}/{total})", index + 1)
    } else {
        String::new()
    };
    let tail = format!("{counter}^7: {setup}{tyres}");
    let car = crate::models::vehicle::vehicle_label(entry.vehicle, entry.name.as_deref());
    // Preserve setup and tyres if a mod has a very long name.
    let car = fit_chat(car, MTC_MAX_BYTES.saturating_sub(2 + tail.len()));
    fit_chat(format!("^3{car}{tail}"), MTC_MAX_BYTES)
}

pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    if let Some(bar) = zinc.garage_bar(ucid, cx) {
        let countdown = prompts::garage_countdown(zinc, cx, ui);
        return garage_bar_view(bar, countdown, |step| Msg::GarageVariant(ucid, step));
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
    let secondary = secondary_items();
    let text = pick_slide(&primary, &secondary, zinc, cx, ui);
    if in_lobby && zinc.is_setting_up(cx) {
        lobby_bar("^3Loading next track", text)
    } else if in_lobby
        && matches!(cx.director().phase, DirectorPhase::Ready { .. })
        && let Some(venue) = zinc.active_combo(cx).map(ZincCombo::display_name)
    {
        lobby_bar(
            &format!("^7{}", fit_chars(venue, text_capacity(VENUE_WIDTH))),
            text,
        )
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

fn venue_pill<M>(venue: &str) -> Node<M> {
    let style = BtnStyle::default().light().white();
    let label = format!("^7{}", fit_chars(venue, text_capacity(VENUE_WIDTH)));
    ui::text(label, style)
        .key("topbar-venue")
        .w(VENUE_WIDTH)
        .h(BUTTON_HEIGHT)
        .flex_shrink(0)
}

fn lobby_bar(left_pill: &str, status: String) -> Node<Msg> {
    let style = BtnStyle::default().light().white();
    ui::row([
        ui::text(left_pill, style)
            .key("topbar-venue")
            .w(VENUE_WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0),
        ui::text(status, style)
            .key("topbar-status")
            .w(WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0),
    ])
    .gap(LOBBY_GAP)
    .position_fixed()
    .top(0)
    .right(GARAGE_RIGHT_INSET)
    .h(BUTTON_HEIGHT)
}

pub(crate) fn garage_bar_view<M>(
    bar: GarageBar,
    countdown: Option<String>,
    on_step: impl Fn(GarageStep) -> M,
) -> Node<M> {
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
    items.push(garage_button(bar, on_step));
    ui::row(items)
        .always_on()
        .gap(1)
        .position_fixed()
        .top(0)
        .right(GARAGE_RIGHT_INSET)
        .h(BUTTON_HEIGHT)
}

fn garage_button<M>(bar: GarageBar, on_step: impl Fn(GarageStep) -> M) -> Node<M> {
    let style = BtnStyle::default().light().white();
    if bar.variant_count > 1 {
        ui::row([
            ui::clickable("<", style, on_step(GarageStep::Prev))
                .key("garage-prev")
                .w(NAV_BUTTON_WIDTH)
                .h(BUTTON_HEIGHT)
                .flex_shrink(0),
            ui::text(bar.text, style)
                .key("garage-text")
                .flex_grow(1)
                .h(BUTTON_HEIGHT),
            ui::clickable(">", style, on_step(GarageStep::Next))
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

fn secondary_items() -> [&'static str; 2] {
    ["^8Type ^3!help ^8for commands", "^8Visit ^7lfspla^3.net"]
}

/// Interleave `status` on every even step and `secondary` items on odd steps
/// so status is always shown first and half of the time overall.
fn pick_slide(
    status: &str,
    secondary: &[&str],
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
        secondary[index].to_owned()
    }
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
