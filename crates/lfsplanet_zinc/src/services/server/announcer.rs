//! Periodic server chat, independent of racing, scoring, and licence checks.

use std::time::Duration;

use anyhow::ensure;
use insim::identifiers::ConnectionId;
use insim_extra::kitcar::{Context, Effects, Input, Service};

use super::zinc::licence::MTC_MAX_BYTES;
use crate::settings::AnnouncerSettings;

#[derive(Debug)]
pub(super) struct Announcer {
    interval: Duration,
    messages: Vec<String>,
    next: usize,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Announce;

impl Announcer {
    pub(super) fn new(settings: &AnnouncerSettings) -> anyhow::Result<Self> {
        ensure!(
            settings.interval_seconds > 0,
            "zinc.announcer.interval_seconds must be positive"
        );
        for message in &settings.messages {
            ensure!(
                !message.trim().is_empty(),
                "zinc.announcer messages must not be blank"
            );
            ensure!(
                message.len() <= MTC_MAX_BYTES && !message.contains(['\n', '\r']),
                "zinc.announcer messages must be single lines of at most {MTC_MAX_BYTES} bytes"
            );
        }
        Ok(Self {
            interval: Duration::from_secs(settings.interval_seconds),
            messages: settings.messages.clone(),
            next: 0,
        })
    }
}

impl Service for Announcer {
    type Msg = Announce;

    fn update(&mut self, input: Input<Announce>, cx: &Context<'_>) -> Effects<Announce> {
        if self.messages.is_empty() {
            return Effects::none();
        }
        match input {
            Input::Started => Effects::new().after(self.interval, Announce),
            Input::Msg(Announce) => {
                let mut effects = Effects::new().after(self.interval, Announce);
                if cx
                    .world()
                    .connections()
                    .any(|conn| conn.ucid != ConnectionId::LOCAL)
                {
                    effects = effects.message(self.messages[self.next].clone(), ConnectionId::ALL);
                    self.next = (self.next + 1) % self.messages.len();
                }
                effects
            }
            _ => Effects::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use insim::{Packet, insim::Ncn};
    use insim_extra::world::World;

    use super::*;

    #[test]
    fn waits_before_announcing_rotates_messages_and_skips_empty_servers() {
        let mut announcer = Announcer::new(&AnnouncerSettings {
            interval_seconds: 300,
            messages: vec!["First".into(), "Second".into()],
        })
        .unwrap();
        let mut world = World::new();
        let now = Instant::now();
        let started = announcer.update(Input::Started, &Context::new(&world, now));
        assert_eq!(started.packets_sent().count(), 0);
        assert_eq!(started.timers().count(), 1);
        let idle = announcer.update(Input::Msg(Announce), &Context::new(&world, now));
        assert_eq!(idle.packets_sent().count(), 0);
        assert_eq!(idle.timers().count(), 1);
        let _ = world.apply(
            &Ncn {
                ucid: ConnectionId(2),
                uname: "bob".into(),
                ..Default::default()
            }
            .into(),
        );
        for expected in ["First", "Second", "First"] {
            let effects = announcer.update(Input::Msg(Announce), &Context::new(&world, now));
            let packets: Vec<_> = effects.packets_sent().collect();
            assert!(
                matches!(packets.as_slice(), [Packet::Mtc(mtc)] if mtc.ucid == ConnectionId::ALL && mtc.text == expected)
            );
            assert_eq!(effects.timers().count(), 1);
        }
        assert!(
            announcer
                .update(Input::Stopping, &Context::new(&world, now))
                .is_empty()
        );
    }

    #[test]
    fn empty_messages_disable_timers_and_invalid_configuration_fails() {
        let mut settings = AnnouncerSettings {
            messages: vec![],
            ..AnnouncerSettings::default()
        };
        let mut announcer = Announcer::new(&settings).unwrap();
        let world = World::new();
        let cx = Context::new(&world, Instant::now());
        assert!(announcer.update(Input::Started, &cx).is_empty());
        settings.interval_seconds = 0;
        assert!(Announcer::new(&settings).is_err());
        settings.interval_seconds = 300;
        for message in [
            " ".into(),
            "two\nlines".into(),
            "x".repeat(MTC_MAX_BYTES + 1),
        ] {
            settings.messages = vec![message];
            assert!(Announcer::new(&settings).is_err());
        }
    }
}
