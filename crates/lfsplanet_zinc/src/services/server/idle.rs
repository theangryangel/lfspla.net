//! A spectator lobby for exercising mode changes without running a game.

use insim::{identifiers::ConnectionId, insim::BtnStyle};
use insim_extra::{
    kitcar::{Context, Effects, Input, Service},
    ui::{self, Node, Ui},
    world::WorldEvent,
};

#[derive(Debug)]
pub(super) struct Idle;

impl Service for Idle {
    type Msg = ();

    fn update(&mut self, input: Input<()>, _: &Context<'_>) -> Effects<()> {
        let target = match input {
            Input::Started => ConnectionId::ALL,
            Input::World(WorldEvent::Connected(event)) => event.info.ucid,
            _ => return Effects::none(),
        };
        Effects::new().message(
            "^3ZINC is taking a breather.^7 Relax in the lobby; normal racing will return soon.",
            target,
        )
    }

    fn view(&self, _: ConnectionId, _: &mut Ui<'_, ()>, _: &Context<'_>) -> Option<Node<()>> {
        Some(
            ui::background(BtnStyle::default().light())
                .flex()
                .flex_col()
                .p(2)
                .position_fixed()
                .left(40)
                .bottom(55)
                .w(90)
                .with_child(
                    ui::text("ZINC is taking a breather", BtnStyle::default().yellow()).h(5),
                )
                .with_child(
                    ui::text(
                        "Relax in the lobby. Racing will return soon.",
                        BtnStyle::default().white(),
                    )
                    .h(5),
                ),
        )
    }
}
