//! Clickable command reference, sharing the normal dialog slot.

use insim::identifiers::ConnectionId;
use insim_extra::ui::Node;

use super::super::zinc::{Cmd, Msg, Panel};
use super::dialog::Dialog;

pub(crate) fn render(ucid: ConnectionId, admin: bool, has_motd: bool) -> Node<Msg> {
    let mut dialog = Dialog::new("ZINC help")
        .width(104)
        .line("Select a command to run it.");
    for (cmd, label) in [
        (
            Cmd::Cars,
            "!cars / !track - Venue vehicles and setup requirements",
        ),
        (Cmd::Top, "!top - Leaderboard from #1"),
        (Cmd::Rank, "!rank - Leaderboard at your position"),
        (
            Cmd::Stats,
            "!stats - Your points, safety rating and incidents",
        ),
    ] {
        dialog = dialog.choice(label, Msg::HelpCommand(ucid, cmd));
    }
    if has_motd {
        dialog = dialog.choice("!motd - Welcome message", Msg::HelpCommand(ucid, Cmd::Motd));
    }
    dialog = dialog.choice(
        "!uidebug - Toggle HUD and prompt preview",
        Msg::HelpCommand(ucid, Cmd::Uidebug),
    );
    if admin {
        dialog = dialog
            .line("Admin commands")
            .choice(
                "!advance - Advance to the next stage",
                Msg::HelpCommand(ucid, Cmd::Advance),
            )
            .choice(
                "!rotate - Move to the next combo now",
                Msg::HelpCommand(ucid, Cmd::Rotate { combo: None }),
            )
            .line("Specific combo: !rotate <id>")
            .choice(
                "!xp - Show XP rate",
                Msg::HelpCommand(
                    ucid,
                    Cmd::Xp {
                        action: None,
                        rate: None,
                    },
                ),
            )
            .line("Set XP rate: !xp rate <1-255>");
    }
    dialog.close(Msg::Close(Panel::Help, ucid)).build()
}
