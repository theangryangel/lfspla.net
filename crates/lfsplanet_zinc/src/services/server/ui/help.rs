//! Clickable command reference, sharing the normal dialog slot.

use insim::identifiers::ConnectionId;
use insim_extra::ui::Node;

use super::super::zinc::{Msg, Panel};
use super::dialog::Dialog;

pub(crate) fn render(ucid: ConnectionId, admin: bool, has_motd: bool) -> Node<Msg> {
    let mut dialog = Dialog::new("ZINC help")
        .width(104)
        .line("Select a command to run it.");
    for (name, label) in [
        (
            "cars",
            "!cars / !track - Available cars and setup requirements",
        ),
        (
            "rank",
            "!rank / !stats - Your points, safety rating and unlocks",
        ),
        ("top", "!top - Leaderboard"),
    ] {
        dialog = dialog.choice(label, Msg::HelpCommand(ucid, name));
    }
    if has_motd {
        dialog = dialog.choice("!motd - Welcome message", Msg::HelpCommand(ucid, "motd"));
    }
    dialog = dialog.choice(
        "!uidebug - Toggle HUD and prompt preview",
        Msg::HelpCommand(ucid, "uidebug"),
    );
    if admin {
        dialog = dialog
            .line("Admin commands")
            .choice(
                "!rotate - Move to the next combo now",
                Msg::HelpCommand(ucid, "rotate"),
            )
            .line("Specific combo: !rotate <id>")
            .choice("!xp - Show XP rate", Msg::HelpCommand(ucid, "xp"))
            .line("Set XP rate: !xp rate <1-255>");
    }
    dialog.close(Msg::Close(Panel::Help, ucid)).build()
}
