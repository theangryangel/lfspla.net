//! Temporary lower-left prompts; progression lives in the on-demand dialogs.

use insim::{
    identifiers::ConnectionId,
    insim::{BtnStyle, RaceFlags},
};
use insim_extra::{
    director::DirectorPhase,
    kitcar::Context,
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
    if let Some(line) = countdown(zinc, cx, ui, false) {
        prompts.push(message(&line).key("countdown"));
    }
    if let Some(hint) = grace_vote_hint(zinc, cx) {
        prompts.push(message(hint).key("vote_hint"));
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

fn countdown(zinc: &Zinc, cx: &Context<'_>, ui: &mut Ui<'_, Msg>, compact: bool) -> Option<String> {
    if zinc.is_setting_up(cx) {
        if !compact && cx.world().session().is_none() {
            return None;
        }
        return Some(
            if compact {
                "^3Loading next track"
            } else {
                "^3Loading the next track"
            }
            .to_owned(),
        );
    }
    let director = cx.director();
    match director.phase {
        DirectorPhase::Practice { ends_at } => {
            let secs = ui.countdown(ends_at);
            let urgent = secs <= URGENT_SECS;
            let colour = if urgent {
                "^1"
            } else if compact {
                "^3"
            } else {
                ""
            };
            let prefix = if compact {
                "Race starts in"
            } else {
                "Practice - race starts in"
            };
            let bang = if urgent { "!" } else { "" };
            Some(format!("{colour}{prefix} {secs}s{bang}"))
        }
        DirectorPhase::Racing {
            grace_until: Some(at),
        } => {
            let secs = ui.countdown(at);
            let urgent = secs <= URGENT_SECS;
            let bang = if urgent { "!" } else { "" };
            let last_race = director.rounds.is_some_and(|(done, of)| done + 1 >= of);
            let colour = if urgent {
                "^1"
            } else if compact || last_race {
                "^3"
            } else {
                ""
            };
            let label = match (compact, last_race) {
                (true, true) => "Track in",
                (false, true) => "Track changes in",
                (_, false) => "Restart in",
            };
            Some(format!("{colour}{label} {secs}s{bang}"))
        }
        _ => None,
    }
}

fn grace_vote_hint(zinc: &Zinc, cx: &Context<'_>) -> Option<&'static str> {
    if zinc.is_setting_up(cx) || zinc.lobby_vote().is_some() {
        return None;
    }
    let director = cx.director();
    if !matches!(
        director.phase,
        DirectorPhase::Racing {
            grace_until: Some(_)
        }
    ) {
        return None;
    }
    let last_race = director.rounds.is_some_and(|(done, of)| done + 1 >= of);
    Some(if last_race {
        "^7Vote to end to change track now"
    } else {
        "^7Vote to restart to go now"
    })
}

/// Compact countdown text for the always-on garage topbar strip.
pub(super) fn garage_countdown(
    zinc: &Zinc,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Option<String> {
    countdown(zinc, cx, ui, true)
}
