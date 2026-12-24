//! Long-lived Kitcar service owning the admin `!event` chat command.
//!
//! Runs alongside `Announcer` and `NoVote` so neither normal `Zinc` nor
//! individual event formats need to know about switching between modes.

use insim_extra::{
    chat::ChatCommand,
    kitcar::{
        Context, Effects,
        services::router::{Caller, Router},
    },
};
use tokio::sync::mpsc;

use super::SupervisorCommand;

#[derive(Debug, Clone, ChatCommand)]
enum Cmd {
    /// Manage special events: !event start <id> | end | status | list
    #[chat(admin)]
    Event { action: String, id: Option<String> },
    /// Toggle idle mode (pauses ZINC without starting an event).
    #[chat(admin)]
    Idle,
}

pub(crate) struct EventControl {
    tx: mpsc::UnboundedSender<SupervisorCommand>,
}

impl EventControl {
    pub(crate) fn new(tx: mpsc::UnboundedSender<SupervisorCommand>) -> Self {
        Self { tx }
    }
}

pub(crate) fn router(control: EventControl) -> Router<EventControl> {
    Router::new(control).commands(command)
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Router::commands passes Caller by value"
)]
fn command(control: &mut EventControl, caller: Caller, cmd: Cmd, _: &Context<'_>) -> Effects<()> {
    let supervisor_cmd = match cmd {
        Cmd::Idle => SupervisorCommand::ToggleIdle { ucid: caller.ucid },
        Cmd::Event { action, id } => match action.to_ascii_lowercase().as_str() {
            "start" => match id.filter(|id| !id.trim().is_empty()) {
                Some(id) => SupervisorCommand::StartEvent {
                    id,
                    ucid: caller.ucid,
                },
                None => return caller.reply("^1Usage: !event start <id>"),
            },
            "end" => SupervisorCommand::EndEvent { ucid: caller.ucid },
            "status" => SupervisorCommand::Status { ucid: caller.ucid },
            "list" => SupervisorCommand::List { ucid: caller.ucid },
            _ => {
                return caller.reply(
                    "^1Usage: !event start <id> | !event end | !event status | !event list",
                );
            }
        },
    };
    if control.tx.send(supervisor_cmd).is_err() {
        return caller.reply("^1Event supervisor is not running");
    }
    Effects::none()
}
