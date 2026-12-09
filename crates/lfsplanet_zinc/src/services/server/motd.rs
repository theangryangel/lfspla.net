//! Configured welcome message using the same shell as Zinc's other dialogs.

use std::collections::HashMap;

use insim::{Packet, identifiers::ConnectionId, insim::MsoUserType};
use insim_extra::{
    kitcar::{Context, Effects, Input, Service, services::motd::MotdCommand},
    ui::{Node, Ui},
    world::WorldEvent,
};

use super::ui::dialog::{Dialog, auto_width, inner_width, paginate, text_capacity, wrap};
use crate::settings::MotdSettings;

const LINES_PER_PAGE: usize = 20;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Msg {
    Close(ConnectionId),
    Page(ConnectionId, usize),
}

#[derive(Debug)]
pub(crate) struct Motd {
    title: String,
    lines: Vec<String>,
    button: String,
    width: u16,
    open: HashMap<ConnectionId, usize>,
}

impl Motd {
    pub(crate) fn new(settings: &MotdSettings) -> Self {
        let width = auto_width(&settings.title, &settings.lines);
        Self {
            title: settings.title.clone(),
            lines: settings
                .lines
                .iter()
                .flat_map(|line| wrap(line, text_capacity(inner_width(width))))
                .collect(),
            button: settings.button.clone().unwrap_or_else(|| "CLOSE".into()),
            width,
            open: HashMap::new(),
        }
    }
}

// Match kitcar's command handling: prefixed chat and /i, with any prefix.
fn command_text(input: &Input<Msg>) -> Option<(ConnectionId, &str)> {
    match input.get::<Packet>()? {
        Packet::Mso(mso) if mso.usertype == MsoUserType::Prefix => {
            let text = mso.msg_from_textstart().trim_start();
            let prefix = text.chars().next()?;
            Some((mso.ucid, &text[prefix.len_utf8()..]))
        }
        Packet::Iii(iii) => Some((iii.ucid, iii.msg.as_str())),
        _ => None,
    }
}

impl Service for Motd {
    type Msg = Msg;

    fn update(&mut self, input: Input<Msg>, _: &Context<'_>) -> Effects<Msg> {
        match input {
            Input::World(WorldEvent::Connected(connected)) if !connected.info.ucid.local() => {
                self.open.insert(connected.info.ucid, 0);
            }
            Input::World(WorldEvent::Disconnected(left)) => {
                self.open.remove(&left.ucid);
            }
            Input::Msg(Msg::Close(ucid)) => {
                self.open.remove(&ucid);
            }
            Input::Msg(Msg::Page(ucid, page)) => {
                if let Some(current) = self.open.get_mut(&ucid) {
                    *current = paginate(self.lines.len(), LINES_PER_PAGE, page).0;
                }
            }
            input => {
                if let Some((ucid, text)) = command_text(&input)
                    && let Ok(MotdCommand::Motd) = text.parse()
                {
                    self.open.insert(ucid, 0);
                }
            }
        }
        Effects::none()
    }

    fn view(&self, ucid: ConnectionId, _: &mut Ui<'_, Msg>, _: &Context<'_>) -> Option<Node<Msg>> {
        let &page = self.open.get(&ucid)?;
        let (page, pages) = paginate(self.lines.len(), LINES_PER_PAGE, page);
        let mut dialog = Dialog::new(&self.title).width(self.width);
        for line in self
            .lines
            .iter()
            .skip(page * LINES_PER_PAGE)
            .take(LINES_PER_PAGE)
        {
            dialog = dialog.raw_line(line);
        }
        if pages > 1 {
            dialog = dialog.pagination(page, pages, |page| Msg::Page(ucid, page));
        }
        Some(dialog.button(&self.button, Msg::Close(ucid)).build())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use insim::insim::{Btc, BtnStyleFlags, Cnl, Iii, Mso, Ncn};
    use insim_extra::{
        ui::{Screen, id_pool::ClickIdPool},
        world::World,
    };

    use super::*;

    #[test]
    fn welcome_closes_per_player_reopens_and_clears_on_disconnect() {
        let mut motd = Motd::new(&MotdSettings {
            title: "Welcome".into(),
            lines: vec!["Race clean.".into()],
            button: None,
        });
        let mut world = World::new();
        for ucid in [0, 2, 3] {
            for event in world.apply(
                &Ncn {
                    ucid: ConnectionId(ucid),
                    ..Default::default()
                }
                .into(),
            ) {
                let _ = motd.update(Input::World(event), &Context::new(&world, Instant::now()));
            }
        }
        assert!(!motd.open.contains_key(&ConnectionId(0)));
        assert_eq!(motd.open.len(), 2);
        let cx = Context::new(&world, Instant::now());
        let _ = motd.update(Input::Msg(Msg::Close(ConnectionId(2))), &cx);
        assert!(!motd.open.contains_key(&ConnectionId(2)));
        assert!(motd.open.contains_key(&ConnectionId(3)));
        let _ = motd.update(
            Input::Packet(
                Mso {
                    ucid: ConnectionId(2),
                    usertype: MsoUserType::Prefix,
                    msg: "?MOTD".into(),
                    ..Default::default()
                }
                .into(),
            ),
            &cx,
        );
        assert!(motd.open.contains_key(&ConnectionId(2)));
        let _ = motd.update(Input::Msg(Msg::Close(ConnectionId(2))), &cx);
        let _ = motd.update(
            Input::Packet(
                Iii {
                    ucid: ConnectionId(2),
                    msg: "motd".into(),
                    ..Default::default()
                }
                .into(),
            ),
            &cx,
        );
        assert!(motd.open.contains_key(&ConnectionId(2)));
        for event in world.apply(
            &Cnl {
                ucid: ConnectionId(2),
                ..Default::default()
            }
            .into(),
        ) {
            let _ = motd.update(Input::World(event), &Context::new(&world, Instant::now()));
        }
        assert!(!motd.open.contains_key(&ConnectionId(2)));
    }

    #[test]
    fn long_welcome_fits_on_screen_and_pages_with_real_clicks() {
        let mut motd = Motd::new(&MotdSettings {
            title: "Welcome".into(),
            lines: (0..25).map(|i| format!("Welcome line {i}")).collect(),
            button: Some("LET'S RACE".into()),
        });
        let world = World::new();
        let cx = Context::new(&world, Instant::now());
        motd.open.insert(ConnectionId(2), 0);
        let mut screen = Screen::new(ConnectionId(2));
        let mut pool = ClickIdPool::new();
        let packets = screen.render(&mut pool, cx.now(), |ui| {
            motd.view(ConnectionId(2), ui, &cx)
        });
        let mut next = None;
        let primary = packets
            .iter()
            .find_map(|packet| match packet {
                Packet::Btn(btn) if btn.text == "LET'S RACE" => Some(btn),
                _ => None,
            })
            .expect("welcome has its close action");
        assert!(primary.bstyle.flags.contains(BtnStyleFlags::CLICK));
        assert!(primary.bstyle.flags.contains(BtnStyleFlags::DARK));
        assert_eq!(primary.bstyle.colour, insim::insim::BtnStyleColour::Ok);

        for packet in packets {
            if let Packet::Btn(btn) = packet {
                assert!(u16::from(btn.t) + u16::from(btn.h) <= 200);
                assert!(u16::from(btn.l) + u16::from(btn.w) <= 200);
                if btn.text == ">" {
                    next = Some(btn.clickid);
                }
            }
        }
        let click = Btc {
            ucid: ConnectionId(2),
            clickid: next.unwrap(),
            ..Default::default()
        };
        for msg in screen.handle(&click.into(), &mut pool) {
            let _ = motd.update(Input::Msg(msg), &cx);
        }
        assert_eq!(motd.open[&ConnectionId(2)], 1);
        let packets = screen.render(&mut pool, cx.now(), |ui| {
            motd.view(ConnectionId(2), ui, &cx)
        });
        assert!(
            packets
                .iter()
                .any(|p| matches!(p, Packet::Btn(btn) if btn.text == "Welcome line 24"))
        );
    }
}
