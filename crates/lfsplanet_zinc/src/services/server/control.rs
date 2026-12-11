//! Admin commands remain available when Zinc's game service is stopped.

use insim::{
    identifiers::ConnectionId,
    insim::{JrrAction, Npl},
};
use insim_extra::{
    chat::ChatCommand,
    kitcar::{
        Context, Effects,
        services::router::{Caller, Router},
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, ChatCommand)]
enum Cmd {
    /// Admin: !event idle, !event start <id>, !event stop, !event status.
    #[chat(admin)]
    Event {
        action: Option<String>,
        id: Option<String>,
    },
}

#[derive(Debug)]
pub(super) enum Action {
    Idle,
    Start(i64),
    Stop,
    Status,
}

pub(super) struct Request {
    pub(super) action: Action,
    pub(super) reply: oneshot::Sender<String>,
}

struct Control {
    requests: mpsc::Sender<Request>,
    zinc_enabled: Arc<AtomicBool>,
}

#[derive(Clone)]
pub(super) struct Reply(ConnectionId, String);

pub(super) fn router(
    requests: mpsc::Sender<Request>,
    zinc_enabled: Arc<AtomicBool>,
) -> Router<impl Send, Reply> {
    Router::with_messages(Control {
        requests,
        zinc_enabled,
    })
    .commands(command)
    .on(join_request)
    .on_msg(|_: &mut Control, Reply(ucid, text), _: &Context<'_>| {
        Effects::new().message(text, ucid)
    })
}

fn join_request(control: &mut Control, npl: &Npl, _: &Context<'_>) -> Effects<Reply> {
    if npl.nump != 0 || control.zinc_enabled.load(Ordering::SeqCst) {
        return Effects::none();
    }
    Effects::new()
        .packet(super::zinc::join_reply(npl.ucid, JrrAction::Reject))
        .message(
            "^3ZINC is idle or changing modes. Please relax in the lobby.",
            npl.ucid,
        )
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Router passes callers by value"
)]
fn command(control: &mut Control, caller: Caller, cmd: Cmd, _: &Context<'_>) -> Effects<Reply> {
    let Cmd::Event { action, id } = cmd;
    let action = match (action.as_deref(), id) {
        (None | Some("status"), None) => Action::Status,
        (Some("stop"), None) => Action::Stop,
        (Some("idle"), None) => Action::Idle,
        (Some("start"), Some(id)) => match id.parse::<i64>() {
            Ok(id) if id > 0 => Action::Start(id),
            _ => return caller.reply("^3Use !event start <number>"),
        },
        _ => {
            return caller
                .reply("^3Use !event idle, !event start <id>, !event stop or !event status");
        }
    };
    tracing::info!(uname = %caller.uname, ?action, "admin event command");
    let requests = control.requests.clone();
    let ucid = caller.ucid;
    Effects::new().task(move |_| async move {
        let (reply, result) = oneshot::channel();
        let text = if requests.send(Request { action, reply }).await.is_err() {
            "^1Event controller is unavailable".into()
        } else {
            result
                .await
                .unwrap_or_else(|_| "^1Event controller stopped".into())
        };
        Reply(ucid, text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use insim::Packet;
    use insim_extra::world::World;
    use std::time::Instant;

    #[test]
    fn idle_and_transitions_reject_joins_without_competing_with_zinc() {
        let (requests, _) = mpsc::channel(1);
        let enabled = Arc::new(AtomicBool::new(false));
        let mut control = Control {
            requests,
            zinc_enabled: enabled.clone(),
        };
        let world = World::new();
        let cx = Context::new(&world, Instant::now());
        let mut npl = Npl {
            ucid: ConnectionId(2),
            nump: 0,
            ..Default::default()
        };
        let rejected = join_request(&mut control, &npl, &cx);
        assert!(rejected.packets_sent().any(
            |packet| matches!(packet, Packet::Jrr(jrr) if matches!(jrr.jrraction, JrrAction::Reject))
        ));
        enabled.store(true, Ordering::SeqCst);
        assert!(join_request(&mut control, &npl, &cx).is_empty());
        enabled.store(false, Ordering::SeqCst);
        npl.nump = 1;
        assert!(join_request(&mut control, &npl, &cx).is_empty());
    }
}
