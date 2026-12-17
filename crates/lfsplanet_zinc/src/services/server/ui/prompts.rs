//! Temporary lower-left prompts; progression lives in the on-demand dialogs.

use insim::{
    identifiers::ConnectionId,
    insim::{BtnStyle, RaceFlags},
};
use insim_extra::{
    kitcar::{Context, director::RaceDirectorStatus},
    ui::{self, Node, Ui},
    world::{game::SessionKind, race::FinishStatus},
};

use super::super::zinc::{Msg, Zinc};
use super::{
    BUTTON_HEIGHT,
    dialog::{text_capacity, wrap},
};

/// Threshold below which countdowns switch to an urgent colour.
const URGENT_SECS: u64 = 15;

// A quarter of the screen, above the lobby's Leave button and clocks.
const WIDTH: u16 = 50;
const LEFT_INSET: u16 = 40;
const BOTTOM_INSET: u16 = 55;
const PAD: u16 = 1;
const INNER_WIDTH: u16 = WIDTH - 2 * PAD;

pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    if zinc.ui_preview(ucid) {
        return stack()
            .with_child(message("UI preview"))
            .with_child(vote_row(|_| Msg::HideUiPreview(ucid)))
            .with_child(message("Must pit"))
            .with_child(message("^3Track changes in 24s"))
            .with_child(message("^3Next: Kyoto Mini Oval"));
    }
    let mut prompts = Vec::new();
    if let Some((round, deadline)) = zinc.vote_prompt(cx, ucid) {
        ui.redraw_at(deadline);
        prompts.push(vote_row(|up| Msg::Vote { ucid, round, up }).key("vote"));
    }
    let world = cx.world();
    let must_pit = matches!(world.session(), Some(SessionKind::Race { flags, .. }) if flags.contains(RaceFlags::MUST_PIT))
        && world.players_of(ucid).any(|player| {
            world.entrant_by_plid(player.plid).is_some_and(|entrant| {
                matches!(entrant.status, FinishStatus::Racing) && entrant.pit_stops.is_empty()
            })
        });
    if must_pit {
        prompts.push(message("Must pit").key("pit"));
    }
    if let Some(lines) = cx
        .director()
        .and_then(|director| countdown(director, cx, ui))
    {
        prompts.push(ui::col(lines.into_iter().map(|line| message(&line))).key("countdown"));
    }
    if prompts.is_empty() {
        ui::container()
    } else {
        stack().with_children(prompts)
    }
}

fn stack() -> Node<Msg> {
    ui::background(BtnStyle::default().light())
        .flex()
        .flex_col()
        .p(PAD)
        .position_fixed()
        .bottom(BOTTOM_INSET)
        .left(LEFT_INSET)
        .w(WIDTH)
}

fn message(text: &str) -> Node<Msg> {
    let style = BtnStyle::default().white();
    // Passive text leaves mouse steering unobstructed. Wrap long track names
    // instead of compressing them into a single narrow button.
    ui::col(
        wrap(text, text_capacity(INNER_WIDTH))
            .into_iter()
            .map(|line| ui::text(line, style).h(BUTTON_HEIGHT)),
    )
}

fn vote_row(on_vote: impl Fn(bool) -> Msg) -> Node<Msg> {
    const CHOICE_WIDTH: u16 = 9;
    let style = ui::components::style::panel();
    ui::row(
        [ui::text("Enjoyed this round?", BtnStyle::default().white())
            .flex_grow(1)
            .h(BUTTON_HEIGHT)],
    )
    .with_children([(true, "^2Yes"), (false, "^1No")].map(|(up, label)| {
        ui::clickable(label, style, on_vote(up))
            .w(CHOICE_WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0)
    }))
}

fn racers_on_track(cx: &Context<'_>) -> bool {
    cx.world()
        .live_entrants()
        .any(|entrant| matches!(entrant.status, FinishStatus::Racing))
}

fn countdown(
    director: RaceDirectorStatus<'_>,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Option<Vec<String>> {
    if director.loading {
        return Some(vec!["^3Loading the next track".to_owned()]);
    }
    if let Some(ends_at) = director.warmup_ends_at {
        let secs = ui.countdown(ends_at);
        let line = if secs <= URGENT_SECS {
            format!("^1Practice - race starts in {secs}s!")
        } else {
            format!("Practice - race starts in {secs}s")
        };
        return Some(vec![line]);
    }
    let secs = ui.countdown(director.restart_at?);
    let racing = racers_on_track(cx);
    let urgent = !racing || secs <= URGENT_SECS;
    let max_prefix = if racing { "up to " } else { "" };
    let bang = if urgent { "!" } else { "" };
    let last_race = director.races.is_some_and(|(done, of)| done + 1 >= of);
    if !last_race {
        let colour = if urgent { "^1" } else { "" };
        return Some(vec![format!(
            "{colour}Restart in {max_prefix}{secs}s{bang}"
        )]);
    }
    let colour = if urgent { "^1" } else { "^3" };
    let mut lines = vec![format!(
        "{colour}Track changes in {max_prefix}{secs}s{bang}"
    )];
    if let Some(next) = director.next {
        lines.push(format!("^3Next: {}", next.display_name()));
    }
    Some(lines)
}

/// Compact countdown text for the always-on garage topbar strip.
pub(super) fn garage_countdown(cx: &Context<'_>, ui: &mut Ui<'_, Msg>) -> Option<String> {
    let director = cx.director()?;
    if director.loading {
        return Some("^3Loading next track".to_owned());
    }
    if let Some(ends_at) = director.warmup_ends_at {
        let secs = ui.countdown(ends_at);
        return Some(if secs <= URGENT_SECS {
            format!("^1Race starts in {secs}s!")
        } else {
            format!("^3Race starts in {secs}s")
        });
    }
    let secs = ui.countdown(director.restart_at?);
    let racing = racers_on_track(cx);
    let urgent = !racing || secs <= URGENT_SECS;
    let colour = if urgent { "^1" } else { "^3" };
    let max_prefix = if racing { "up to " } else { "" };
    let bang = if urgent { "!" } else { "" };
    let last_race = director.races.is_some_and(|(done, of)| done + 1 >= of);
    let label = if last_race { "Track in" } else { "Restart in" };
    Some(format!("{colour}{label} {max_prefix}{secs}s{bang}"))
}
