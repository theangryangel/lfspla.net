//! Periodic server chat, independent of racing, scoring, and licence checks.

use std::time::Duration;

use anyhow::ensure;
use insim::identifiers::ConnectionId;
use insim_extra::kitcar::{Context, Effects, Input, Service};

use super::zinc::driver::MTC_MAX_BYTES;
use lfsplanet_zinc::settings::AnnouncerSettings;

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
