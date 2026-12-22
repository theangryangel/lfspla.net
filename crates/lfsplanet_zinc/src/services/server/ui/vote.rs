//! Always-on lobby overlay for voting on the next combo.

use insim::{
    identifiers::ConnectionId,
    insim::{BtnStyle, RaceLaps},
};
use insim_extra::ui::{self, Node, Ui};

use super::dialog::{Align, Dialog, inner_width, table_header, table_row_styled};
use crate::services::server::{
    rotation::ZincCombo,
    zinc::{LobbyVote, Msg},
};

const COLS: [u16; 4] = [38, 28, 18, 12];
const WIDTH: u16 = COLS[0] + COLS[1] + COLS[2] + COLS[3] + 2;
const URGENT_SECS: u64 = 10;

pub(crate) fn render(ucid: ConnectionId, vote: &LobbyVote, ui: &mut Ui<'_, Msg>) -> Node<Msg> {
    let secs = ui.countdown(vote.ends_at);
    let countdown_style = if secs <= URGENT_SECS {
        BtnStyle::default().red().align_right()
    } else {
        BtnStyle::default().yellow().align_right()
    };
    let my_vote = vote.vote_of(ucid);
    let inner = inner_width(WIDTH);

    let header = table_header(&[
        (COLS[0], Align::Left, "Track"),
        (COLS[1], Align::Left, "Class"),
        (COLS[2], Align::Left, "Race"),
        (COLS[3], Align::Right, "Votes"),
    ]);

    let hint = if my_vote.is_some() {
        "^2Vote recorded ^8- click another row to change"
    } else {
        "^8Click a row to vote"
    };

    let mut dialog = Dialog::new("Vote for the next combo")
        .width(WIDTH)
        .badge(format!("{secs}s"), countdown_style)
        .backdrop()
        .line(hint)
        .child(header);

    for (index, combo) in vote.options.iter().enumerate() {
        let count = vote.vote_count(index);
        let selected = my_vote == Some(index);
        dialog = dialog.child(option_row(ucid, index, combo, count, selected, inner));
    }

    dialog.build()
}

fn option_row(
    ucid: ConnectionId,
    index: usize,
    combo: &ZincCombo,
    votes: usize,
    selected: bool,
    inner: u16,
) -> Node<Msg> {
    let title_style = if selected {
        BtnStyle::default().green()
    } else {
        BtnStyle::default().white()
    };
    let class_style = BtnStyle::default().yellow();
    let race_style = BtnStyle::default().white();
    let count_style = if selected {
        BtnStyle::default().green()
    } else if votes > 0 {
        BtnStyle::default().white()
    } else {
        BtnStyle::default().light_grey()
    };

    let vehicles = format_vehicles(combo);
    let race = format_race(combo);
    let votes_label = votes.to_string();

    let cells = table_row_styled(
        index,
        &[
            (COLS[0], Align::Left, combo.display_name(), title_style),
            (COLS[1], Align::Left, &vehicles, class_style),
            (COLS[2], Align::Left, &race, race_style),
            (COLS[3], Align::Right, &votes_label, count_style),
        ],
    );

    let hit = ui::clickable(
        "",
        BtnStyle::default(),
        Msg::LobbyVote {
            ucid,
            option: index,
        },
    )
    .key(format!("vote-opt-hit-{index}"))
    .position_absolute()
    .inset(0);

    ui::container()
        .key(format!("vote-opt-{index}"))
        .position_relative()
        .w(inner)
        .with_child(cells)
        .with_child(hit)
}

fn format_vehicles(combo: &ZincCombo) -> String {
    let mut classes: Vec<&str> = Vec::new();
    for entry in &combo.meta.entries {
        if let Some(class) = entry.class()
            && !classes.contains(&class)
        {
            classes.push(class);
        }
    }
    if classes.len() > 2 {
        return format!("{}, {} +{}", classes[0], classes[1], classes.len() - 2);
    }
    if !classes.is_empty() {
        return classes.join(" / ");
    }

    let mut codes: Vec<String> = Vec::new();
    for entry in &combo.meta.entries {
        let code = entry.vehicle.to_string();
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    if codes.is_empty() {
        return "Open".to_owned();
    }
    if codes.len() > 3 {
        let head = codes[..3].join(", ");
        format!("{head} +{}", codes.len() - 3)
    } else {
        codes.join(", ")
    }
}

fn format_race(combo: &ZincCombo) -> String {
    let length = match combo.config.laps {
        RaceLaps::Practice => "Practice".to_owned(),
        RaceLaps::Untimed => "Untimed".to_owned(),
        RaceLaps::Laps(1) => "1 lap".to_owned(),
        RaceLaps::Laps(n) => format!("{n} laps"),
        RaceLaps::Hours(1) => "1 hr".to_owned(),
        RaceLaps::Hours(n) => format!("{n} hrs"),
        _ => "Race".to_owned(),
    };
    let mut summary = match combo.config.rounds {
        Some(rounds) if rounds > 1 => format!("{rounds} x {length}"),
        _ => length,
    };
    if combo.config.must_pit {
        summary.push_str(" (pit)");
    }
    summary
}
