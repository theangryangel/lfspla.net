//! Race lifecycle, result scoring, and live incident event handlers.

use insim::{
    identifiers::{ConnectionId, PlayerId},
    insim::{
        Con, Flg, FlgType, Mso, Obh, PenaltyInfo, PlayerType, RaceConfirmFlags, RaceFlags, Res,
        Tiny, TinyType, Vtn, VtnAction,
    },
};
use insim_extra::{
    director::{DirectorEvent, DirectorPhase, Layout},
    kitcar::{Context, Effects},
    world::{
        World,
        event::{LobbyEntered, SessionEnded, SessionStarted, TrackChanged},
        game::SessionKind,
        race::{FinishStatus, RaceEvent},
    },
};

use time::OffsetDateTime;

use super::{
    Msg, Zinc,
    driver::{MTC_MAX_BYTES, fit_chat},
    race::{Incident, IncidentFeedback, Race},
};
use crate::{
    models::incident::IncidentKind,
    race_length::RaceLength,
    safety::{DISQUALIFIED, SafetyMode, apply_delta, format_delta, format_rating},
    services::server::{guard::spec_packet, replays::parse_saved_replay, rotation::ZincCombo},
};

fn connection_by_uname<'a>(
    world: &'a World,
    uname: &str,
) -> Option<(ConnectionId, &'a str, &'a str)> {
    world
        .connections()
        .find(|conn| conn.uname.eq_ignore_ascii_case(uname))
        .map(|conn| (conn.ucid, conn.uname.as_str(), conn.pname.as_str()))
}

/// The connection of a human still racing as `plid`: in a race, and not
/// yet finished. Yellows and collisions only count against them.
fn racer(world: &World, plid: PlayerId) -> Option<ConnectionId> {
    let racing = world.session().is_some_and(SessionKind::is_race)
        && world
            .entrant_by_plid(plid)
            .is_some_and(|entrant| matches!(entrant.status, FinishStatus::Racing));
    if !racing {
        return None;
    }
    let player = world.player(plid)?;
    if player.ptype.contains(PlayerType::AI) {
        return None;
    }
    Some(world.connection(player.ucid)?.ucid)
}

impl Zinc {
    pub(super) fn announce_venue_if_changed(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        let Some(combo) = self.active_combo(cx) else {
            return Effects::none();
        };
        if self.announced_combo.as_deref() == Some(combo.meta.combo_id.as_str()) {
            return Effects::none();
        }
        let announcement = format_venue_announcement(combo);
        self.announced_combo = Some(combo.meta.combo_id.clone());
        Effects::new().message(announcement, ConnectionId::ALL)
    }

    fn grant_points(
        &mut self,
        ucid: ConnectionId,
        delta: u32,
        notice: impl FnOnce(u32) -> String,
    ) -> Effects<Msg> {
        let driver = self.driver_mut(ucid);
        driver.points = driver.points.saturating_add(delta);
        Effects::new().message(notice(driver.points), ucid)
    }

    pub(super) fn finish_race(&mut self, world: &World) -> Effects<Msg> {
        let Some(finished) = self.race.take().and_then(|race| race.finish(world)) else {
            return Effects::none();
        };
        self.store.record_race(finished.record, finished.replay);

        let mut effects = Effects::none();
        for award in finished.safety_awards {
            let Some((ucid, _, _)) = connection_by_uname(world, &award.uname) else {
                continue;
            };
            let driver = self.driver_mut(ucid);
            driver.safety_rating = apply_delta(driver.safety_rating, award.delta);
            if award.delta != 0 {
                let colour = if award.delta > 0 { "^2" } else { "^1" };
                effects = effects.message(
                    format!(
                        "{colour}{} SR^7 (now ^6{}^7)",
                        format_delta(award.delta),
                        format_rating(driver.safety_rating)
                    ),
                    ucid,
                );
            }
        }
        for award in finished.point_awards {
            let Some((ucid, _, _)) = connection_by_uname(world, &award.uname) else {
                tracing::info!(
                    uname = %award.uname,
                    points = award.total,
                    "points awarded to departed driver"
                );
                continue;
            };
            let point_effects = self.grant_points(ucid, award.total, |points| {
                tracing::info!(
                    uname = %award.uname,
                    total = award.total,
                    finish = award.finish,
                    bonus = award.bonus.as_ref().map(|b| b.bonus),
                    position = award.bonus.as_ref().map(|b| b.position),
                    class = ?award.bonus.as_ref().and_then(|b| b.class.as_deref()),
                    points,
                    "race points awarded"
                );
                let plural = if award.total == 1 { "" } else { "s" };
                match &award.bonus {
                    Some(bonus) => match &bonus.class {
                        Some(class) => format!(
                            "^2+{} point{plural}^7 (+{} finish, +{} P{} in {class}) - you have ^2{points}",
                            award.total, award.finish, bonus.bonus, bonus.position
                        ),
                        None => format!(
                            "^2+{} point{plural}^7 (+{} finish, +{} P{}) - you have ^2{points}",
                            award.total, award.finish, bonus.bonus, bonus.position
                        ),
                    },
                    None => format!("^2+{} point{plural}^7 - you have ^2{points}", award.total),
                }
            });
            effects = effects.and(point_effects);
        }
        effects
    }
}

/// Record a confirmed, clean result; total points (finish + any class/podium
/// bonus) are granted and reported together when the race finishes.
pub(super) fn result(zinc: &mut Zinc, res: &Res, cx: &Context<'_>) -> Effects<Msg> {
    if res.reqi.0 != 0 || !res.confirm.contains(RaceConfirmFlags::CONFIRMED) {
        return Effects::none();
    }
    let Some(race) = &mut zinc.race else {
        return Effects::none();
    };
    // Keep final flags even for disqualified results that earn no points.
    race.confirm_result(cx.world(), res);
    let ai = cx
        .world()
        .player(res.plid)
        .is_some_and(|player| player.ptype.contains(PlayerType::AI));
    if res.confirm.intersects(DISQUALIFIED) || res.resultnum == 255 || res.uname.is_empty() || ai {
        return Effects::none();
    }
    if let Some(cap) = race.exceeded_incident_cap(&res.uname) {
        let effects = connection_by_uname(cx.world(), &res.uname).map_or_else(
            Effects::none,
            |(ucid, _, _)| {
                Effects::new().message(
                    format!("^1No points awarded^7 (reached {cap}x incident limit)"),
                    ucid,
                )
            },
        );
        tracing::info!(
            uname = %res.uname,
            cap,
            "result forfeited due to incident limit"
        );
        return effects;
    }
    let _ = race.award(&res.uname);
    Effects::none()
}

fn incident_feedback_effects(ucid: ConnectionId, fb: IncidentFeedback) -> Effects<Msg> {
    let mut effects = Effects::new().message(
        format!(
            "^3+{}x^7 ({}) - race total: ^3{}/{}x",
            fb.added_x, fb.label, fb.total_x, fb.cap
        ),
        ucid,
    );
    if fb.crossed_cap {
        effects = effects.message(
            format!(
                "^1Incident limit reached ({}/{}x)^7 - no points will be awarded this race",
                fb.total_x, fb.cap
            ),
            ucid,
        );
    } else if fb.crossed_warning {
        effects = effects.message(
            format!(
                "^1Incident warning ({}/{}x)^7 - reaching {}x forfeits race points",
                fb.total_x, fb.cap, fb.cap
            ),
            ucid,
        );
    }
    effects
}

fn record_incident(
    zinc: &mut Zinc,
    world: &World,
    plid: PlayerId,
    incident: Incident,
) -> Effects<Msg> {
    let Some(ucid) = racer(world, plid) else {
        return Effects::none();
    };
    zinc.race
        .as_mut()
        .and_then(|race| race.incident(world, plid, incident))
        .map_or_else(Effects::none, |fb| incident_feedback_effects(ucid, fb))
}

pub(super) fn flagged(zinc: &mut Zinc, flg: &Flg, cx: &Context<'_>) -> Effects<Msg> {
    let Some(ucid) = racer(cx.world(), flg.plid) else {
        return Effects::none();
    };
    match (flg.flag, flg.offon) {
        (FlgType::Yellow, true) => {
            if cx.world().players().count() <= 1 {
                return Effects::none();
            }
            zinc.driver_mut(ucid).yellows += 1;
            record_incident(
                zinc,
                cx.world(),
                flg.plid,
                Incident::new(IncidentKind::YellowFlag),
            )
        }
        (FlgType::Blue, true) => {
            let car_behind = (flg.carbehind.0 != 0).then_some(flg.carbehind);
            if let Some(race) = &mut zinc.race {
                race.blue_flag_shown(cx.world(), flg.plid, car_behind);
            }
            Effects::none()
        }
        (FlgType::Blue, false) => {
            let yielded = zinc
                .race
                .as_mut()
                .is_some_and(|race| race.blue_flag_cleared(cx.world(), flg.plid));
            if yielded {
                Effects::new().message("^2Clean blue flag yield^7 (+SR bonus)", ucid)
            } else {
                Effects::none()
            }
        }
        _ => Effects::none(),
    }
}

pub(super) fn collided(zinc: &mut Zinc, con: &Con, cx: &Context<'_>) -> Effects<Msg> {
    let mut effects = Effects::none();
    let speed = con.spclose.to_metres_per_sec();
    let now = cx.now();
    for (plid, other) in [(con.a.plid, con.b.plid), (con.b.plid, con.a.plid)] {
        if let Some(ucid) = racer(cx.world(), plid) {
            if let Some(race) = &mut zinc.race {
                race.mark_blue_flag_collision(plid);
                let (is_new, feedback) = race.record_collision(cx.world(), plid, other, speed, now);
                if is_new {
                    zinc.driver_mut(ucid).collisions += 1;
                }
                if let Some(fb) = feedback {
                    effects = effects.and(incident_feedback_effects(ucid, fb));
                }
            } else {
                zinc.driver_mut(ucid).collisions += 1;
            }
        }
    }
    effects
}

pub(super) fn object_hit(zinc: &mut Zinc, obh: &Obh, cx: &Context<'_>) -> Effects<Msg> {
    record_incident(
        zinc,
        cx.world(),
        obh.plid,
        Incident {
            closing_speed: Some(obh.spclose.to_metres_per_sec()),
            detail: Some(serde_json::json!({
                "index": obh.index,
                "layout_object": obh.flags.is_layout_object(),
            })),
            ..Incident::new(IncidentKind::ObjectHit)
        },
    )
}

pub(super) fn track_changed(zinc: &mut Zinc, _: &TrackChanged, cx: &Context<'_>) -> Effects<Msg> {
    zinc.garage_ui.reset_all();
    zinc.announce_venue_if_changed(cx)
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
pub(super) fn lobby_entered(zinc: &mut Zinc, _: &LobbyEntered, cx: &Context<'_>) -> Effects<Msg> {
    zinc.ensure_initial_rotation(cx)
}

pub(super) fn session_started(
    zinc: &mut Zinc,
    event: &SessionStarted,
    cx: &Context<'_>,
) -> Effects<Msg> {
    let world = cx.world();
    if zinc.lobby_vote().is_some() || zinc.loading_combo {
        let effects = world
            .players()
            .filter_map(|player| spec_packet(world, player.ucid, player.ptype, &player.pname))
            .fold(Effects::none(), Effects::packet);
        return effects
            .packet(insim_extra::commands::end())
            .message("^3Vote still in progress", ConnectionId::ALL);
    }
    zinc.announced_grace_vote = false;
    let effects = zinc.finish_race(world).and(zinc.recheck_tyres(cx));
    let SessionKind::Race { laps, flags, .. } = event.kind else {
        return effects;
    };
    let combo = zinc.active_combo(cx);
    let layout = combo.and_then(|combo| match &combo.config.layout {
        Some(Layout::Axload(name)) => Some(name.clone()),
        _ => None,
    });
    let meta = combo.map(|combo| combo.meta.clone());
    let must_pit = flags.contains(RaceFlags::MUST_PIT);
    zinc.race = RaceLength::try_from(laps)
        .ok()
        .and_then(|length| Race::start(world, layout, length, must_pit, meta, zinc.xp_rate));
    if zinc.race.is_none() {
        tracing::warn!(?laps, "a race started that can't be recorded");
    }
    if zinc.race.is_some() && zinc.xp_rate != 1 {
        return effects.message(
            format!("^3This race awards {}x XP", zinc.xp_rate),
            ConnectionId::ALL,
        );
    }
    effects
}

pub(super) fn session_ended(zinc: &mut Zinc, _: &SessionEnded, cx: &Context<'_>) -> Effects<Msg> {
    zinc.announced_grace_vote = false;
    zinc.finish_race(cx.world())
}

pub(super) fn message_out(zinc: &mut Zinc, mso: &Mso, _: &Context<'_>) -> Effects<Msg> {
    let Some(saved) = parse_saved_replay(mso, OffsetDateTime::now_utc()) else {
        return Effects::none();
    };
    if let Some(race) = &mut zinc.race
        && race.try_attach_replay(&saved)
    {
        return Effects::none();
    }
    zinc.store.attach_replay(saved);
    Effects::none()
}

fn cancel_vote(ucid: ConnectionId, reason: &str) -> Effects<Msg> {
    Effects::new()
        .packet(Tiny {
            subt: TinyType::Vtc,
            ..Tiny::default()
        })
        .message(reason, ucid)
}

pub(super) fn vote_notify(zinc: &mut Zinc, vtn: &Vtn, cx: &Context<'_>) -> Effects<Msg> {
    if vtn.action == VtnAction::None || vtn.ucid.local() {
        return Effects::none();
    }
    let busy = zinc.is_setting_up(cx) || zinc.lobby_vote().is_some();
    match vtn.action {
        VtnAction::None => Effects::none(),
        VtnAction::Qualify => cancel_vote(vtn.ucid, "^3Sorry, no qualifying votes here"),
        VtnAction::End => {
            if busy {
                cancel_vote(vtn.ucid, "^3Please wait while the next track loads")
            } else {
                Effects::none()
            }
        }
        VtnAction::Restart => {
            if busy {
                return cancel_vote(vtn.ucid, "^3Please wait while the next track loads");
            }
            let director = cx.director();
            let last_race = director.rounds.is_some_and(|(done, of)| done + 1 >= of);
            match director.phase {
                DirectorPhase::Racing {
                    grace_until: Some(_),
                } if !last_race => Effects::none(),
                DirectorPhase::Racing {
                    grace_until: Some(_),
                } => cancel_vote(
                    vtn.ucid,
                    "^3Final round - vote to end to move to the next track",
                ),
                DirectorPhase::Practice { .. } => {
                    cancel_vote(vtn.ucid, "^3Sorry, no restart votes during practice")
                }
                _ => cancel_vote(
                    vtn.ucid,
                    "^3Sorry, restart votes are only allowed once the race is finishing",
                ),
            }
        }
        _ => cancel_vote(vtn.ucid, "^3Sorry, that vote is not allowed here"),
    }
}

pub(super) fn race_event(zinc: &mut Zinc, event: &RaceEvent, cx: &Context<'_>) -> Effects<Msg> {
    let world = cx.world();
    match event {
        RaceEvent::ResultConfirmed { id, .. } => {
            if let Some(race) = &mut zinc.race {
                race.offer_vote(world, *id, cx.now());
            }
            announce_grace_vote_if_needed(zinc, cx)
        }
        RaceEvent::EntrantJoined { id, plid } | RaceEvent::EntrantRejoined { id, plid } => {
            if let Some(race) = &mut zinc.race {
                let handicap = zinc.guard.handicap(*plid);
                race.joined(world, *id, *plid, handicap);
            }
            Effects::none()
        }
        RaceEvent::PenaltyChanged {
            plid,
            oldpen,
            newpen,
            reason,
            ..
        } if oldpen != newpen
            && matches!(
                newpen,
                PenaltyInfo::Dt | PenaltyInfo::Sg | PenaltyInfo::Seconds30 | PenaltyInfo::Seconds45
            ) =>
        {
            record_incident(
                zinc,
                world,
                *plid,
                Incident {
                    detail: Some(serde_json::json!({ "penalty": newpen, "reason": reason })),
                    ..Incident::new(IncidentKind::Penalty)
                },
            )
        }
        RaceEvent::TeleportedToPits { plid, .. } => record_incident(
            zinc,
            world,
            *plid,
            Incident::new(IncidentKind::TeleportToPits),
        ),
        _ => Effects::none(),
    }
}

pub(super) fn director_event(
    zinc: &mut Zinc,
    event: &DirectorEvent,
    cx: &Context<'_>,
) -> Effects<Msg> {
    match event {
        DirectorEvent::Ready(_) => zinc.announce_venue_if_changed(cx),
        // Normal stage transitions (practice -> race, race 1/2 -> race 2/2) use
        // `/restart` and stay in-session. Any managed session ending into the
        // lobby (final round `/end`, vote to end, manual `/end`) starts a lobby
        // vote (or rotates directly if nobody is connected).
        DirectorEvent::PracticeEnded(_)
        | DirectorEvent::QualifyingEnded(_)
        | DirectorEvent::RaceEnded(_)
            if cx.world().lobby_track().is_some()
                && !zinc.loading_combo
                && zinc.lobby_vote.is_none() =>
        {
            zinc.start_lobby_vote(cx)
        }
        _ => Effects::none(),
    }
}

fn announce_grace_vote_if_needed(zinc: &mut Zinc, cx: &Context<'_>) -> Effects<Msg> {
    if zinc.announced_grace_vote || zinc.is_setting_up(cx) || zinc.lobby_vote().is_some() {
        return Effects::none();
    }
    let director = cx.director();
    if !matches!(
        director.phase,
        DirectorPhase::Racing {
            grace_until: Some(_)
        }
    ) {
        return Effects::none();
    }
    zinc.announced_grace_vote = true;
    let last_race = director.rounds.is_some_and(|(done, of)| done + 1 >= of);
    let notice = if last_race {
        "^3Final round finishing - vote to end to move to the next track"
    } else {
        "^3Race finishing - vote to restart to start the next round early"
    };
    Effects::new().message(notice, ConnectionId::ALL)
}

fn format_venue_announcement(combo: &ZincCombo) -> String {
    let meta = &combo.meta;
    let safety = match meta.safety_mode {
        SafetyMode::Standard => "^2Standard",
        SafetyMode::Relaxed => "^6Relaxed",
        SafetyMode::Suspended => "^8Suspended",
    };
    let author = meta
        .author
        .as_deref()
        .map_or_default(|a| format!(" ^8by {a}"));
    fit_chat(
        format!(
            "^3Venue: ^7{}{author} ^7- SR: {safety}^7 (^3!cars^7)",
            combo.display_name(),
        ),
        MTC_MAX_BYTES,
    )
}
