use std::time::{Duration, Instant};

use insim::{
    Packet,
    core::{speed::ClosingSpeed, track::Track, vehicle::Vehicle},
    insim::{
        Axi, Cnl, Con, ConInfo, Fin, Flg, FlgType, JrrAction, Ncn, Npl, RaceConfirmFlags, RaceLaps,
        Res, Rst, Slc, SoundType, Sta,
    },
};
use insim_extra::kitcar::{
    Input, Service,
    director::{Combo, Handicap, Layout, RaceDirectorStatus},
};
use tokio::sync::mpsc::UnboundedReceiver;

use super::{
    licence::{LadderEntry, test_ladder},
    *,
};
use crate::{
    race_length::RaceLength,
    safety::SafetyMode,
    services::{
        record::RaceRecord,
        server::rotation::{ZincComboEntry, ZincComboMeta},
    },
};

const BOB_UCID: ConnectionId = ConnectionId(2);
const BOB_PLID: PlayerId = PlayerId(5);

struct Harness {
    zinc: Router<Zinc, Msg>,
    world: World,
    records: UnboundedReceiver<RaceRecord>,
    now: Instant,
}

impl Harness {
    fn new(ladder: Ladder) -> Self {
        let (store, records) = Store::recording();
        Self {
            zinc: router(Zinc::new(ladder).with_store(store)),
            world: World::new(),
            records,
            now: Instant::now(),
        }
    }

    fn with_bob(track: &str) -> Self {
        let mut h = Self::new(test_ladder());
        let _ = h.feed(Sta {
            track: track.parse().unwrap(),
            ..Default::default()
        });
        let _ = h.feed(Ncn {
            ucid: BOB_UCID,
            uname: "bob".into(),
            pname: "Bob".into(),
            ..Default::default()
        });
        h
    }

    fn feed(&mut self, packet: impl Into<Packet>) -> Effects<Msg> {
        self.feed_with(packet, None)
    }

    fn feed_with(&mut self, packet: impl Into<Packet>, combo: Option<&Combo>) -> Effects<Msg> {
        let packet = packet.into();
        let events = self.world.apply(&packet).events;
        let cx = make_cx(&self.world, self.now, combo);
        let mut effects = self.zinc.update(Input::Packet(packet), &cx);
        for event in events {
            effects = effects.and(self.zinc.update(Input::World(event), &cx));
        }
        effects
    }

    fn start_race(&mut self, track: &str, combo: Option<&Combo>) {
        let track: Track = track.parse().unwrap();
        let _ = self.feed_with(
            Rst {
                track,
                racelaps: RaceLaps::Laps(3),
                ..Default::default()
            },
            combo,
        );
    }

    fn spawn_bob(&mut self, car: Vehicle) {
        let _ = self.feed(Npl {
            ucid: BOB_UCID,
            plid: BOB_PLID,
            nump: 1,
            cname: car,
            ..Default::default()
        });
    }

    fn end_to_practice(&mut self, track: &str) {
        let _ = self.feed(Rst {
            track: track.parse().unwrap(),
            racelaps: RaceLaps::Practice,
            ..Default::default()
        });
    }

    fn driver(&self) -> Driver {
        self.zinc.state().driver(BOB_UCID)
    }

    fn update(&mut self, input: Input<Msg>, combo: Option<&Combo>) -> Effects<Msg> {
        let cx = make_cx(&self.world, self.now, combo);
        self.zinc.update(input, &cx)
    }

    fn join_req(&mut self, ucid: u8, car: Vehicle, combo: Option<&Combo>) -> Effects<Msg> {
        let req = Npl {
            ucid: ConnectionId(ucid),
            nump: 0,
            cname: car,
            ..Default::default()
        };
        self.update(Input::Packet(req.into()), combo)
    }
}

fn make_cx<'a>(world: &'a World, now: Instant, combo: Option<&'a Combo>) -> Context<'a> {
    let cx = Context::new(world, now);
    match combo {
        Some(combo) => cx.with_director(RaceDirectorStatus {
            combo: Some(combo),
            ..Default::default()
        }),
        None => cx,
    }
}

fn res(confirm: RaceConfirmFlags) -> Res {
    Res {
        plid: BOB_PLID,
        uname: "bob".into(),
        confirm: RaceConfirmFlags::CONFIRMED | confirm,
        ..Default::default()
    }
}

fn answer(effects: &Effects<Msg>) -> Option<JrrAction> {
    effects.packets_sent().find_map(|p| match p {
        Packet::Jrr(jrr) => Some(jrr.jrraction.clone()),
        _ => None,
    })
}

fn chat(effects: &Effects<Msg>) -> Vec<String> {
    effects
        .packets_sent()
        .filter_map(|p| match p {
            Packet::Mtc(mtc) => Some(mtc.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn each_point_unlocks_the_next_rung() {
    let mut h = Harness::with_bob("BL1");
    h.spawn_bob(Vehicle::Uf1);
    let ladder = test_ladder();
    let expected_rungs = [
        vec![Vehicle::Mod(0x1D_FF72)],
        vec![Vehicle::Xfr],
        vec![Vehicle::Xrg],
        vec![Vehicle::Xrt, Vehicle::Rb4, Vehicle::Fxo],
        vec![Vehicle::Lx4],
    ];

    for rung_cars in &expected_rungs {
        h.start_race("BL1", None);
        let effects = h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None);
        let unlocked: Vec<Vehicle> = h
            .driver()
            .unlocked_entries(&ladder)
            .map(|e| e.vehicle)
            .collect();
        assert!(
            rung_cars.iter().all(|c| unlocked.contains(c)),
            "{unlocked:?}"
        );
        let names: Vec<String> = rung_cars.iter().map(ToString::to_string).collect();
        let announced = effects.packets_sent().any(|p| {
            matches!(p, Packet::Mtc(mtc)
                if mtc.ucid == ConnectionId::ALL
                    && mtc.sound == SoundType::Silent
                    && mtc.text.contains(&format!("can now drive ^3{}", names.join(" "))))
        });
        assert!(announced, "{:?}", chat(&effects));
    }

    // Past the top of the ladder, points still count but unlock nothing.
    h.start_race("BL1", None);
    let effects = h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None);
    assert_eq!(h.driver().points, 6);
    assert!(chat(&effects).iter().all(|c| !c.contains("Licence up")));
}

#[test]
fn only_new_clean_confirmed_results_count() {
    let mut h = Harness::with_bob("BL1");
    h.spawn_bob(Vehicle::Uf1);

    // Outside a race (e.g. qualifying), even a confirmed `Res` earns nothing.
    assert!(
        h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None)
            .is_empty()
    );

    h.start_race("BL1", None);
    let ignored = [
        Res {
            confirm: RaceConfirmFlags::MENTIONED,
            ..res(RaceConfirmFlags::empty())
        },
        Res {
            reqi: insim::identifiers::RequestId(3),
            ..res(RaceConfirmFlags::empty())
        },
        Res {
            resultnum: 255,
            ..res(RaceConfirmFlags::empty())
        },
        res(RaceConfirmFlags::PENALTY_DT),
        res(RaceConfirmFlags::PENALTY_SG),
        res(RaceConfirmFlags::DID_NOT_PIT),
    ];
    for r in ignored {
        assert!(h.update(Input::Packet(r.into()), None).is_empty());
    }
    assert_eq!(h.driver().points, 0);

    // At most one point per driver per race even if `Res` arrives twice.
    assert!(
        !h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None)
            .is_empty()
    );
    assert!(
        h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None)
            .is_empty()
    );
    assert_eq!(h.driver().points, 1);
}

#[test]
fn a_driver_who_has_left_still_gets_the_point_in_the_race_record() {
    let mut h = Harness::with_bob("BL1");
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    assert!(!h.zinc.state().connected.contains_key(&BOB_UCID));

    let _ = h.feed(res(RaceConfirmFlags::empty()));
    h.end_to_practice("BL1");

    let race = h.records.try_recv().expect("race recorded");
    assert_eq!(race.entries[0].points, 1);
    assert!(h.zinc.state().connected.is_empty());
}

#[test]
fn yellows_and_collisions_only_count_while_racing() {
    let mut h = Harness::with_bob("BL1");
    let yellow = || Flg {
        plid: BOB_PLID,
        offon: true,
        flag: FlgType::Yellow,
        ..Default::default()
    };
    let contact = || Con {
        a: ConInfo {
            plid: BOB_PLID,
            ..Default::default()
        },
        b: ConInfo {
            plid: PlayerId(6),
            ..Default::default()
        },
        ..Default::default()
    };

    // Lobby: nothing counts.
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.update(Input::Packet(yellow().into()), None);
    let _ = h.update(Input::Packet(contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), (0, 0));

    // Racing: both count; lowered yellow flag doesn't.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.update(Input::Packet(yellow().into()), None);
    let _ = h.update(Input::Packet(contact().into()), None);
    let _ = h.update(
        Input::Packet(
            Flg {
                plid: BOB_PLID,
                offon: false,
                flag: FlgType::Yellow,
                ..Default::default()
            }
            .into(),
        ),
        None,
    );
    assert_eq!((h.driver().yellows, h.driver().collisions), (1, 1));

    // Finished: neither counts.
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.update(Input::Packet(yellow().into()), None);
    let _ = h.update(Input::Packet(contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), (1, 1));
}

#[test]
fn joins_are_let_through_only_in_unlocked_cars() {
    let mut h = Harness::with_bob("BL1");

    for car in [Vehicle::Uf1, Vehicle::Xfg] {
        assert!(
            matches!(answer(&h.join_req(2, car, None)), Some(JrrAction::Spawn)),
            "{car}"
        );
    }
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Mod(0x1D_FF72), None)),
        Some(JrrAction::Reject)
    ));

    let xrg = h.join_req(2, Vehicle::Xrg, None);
    assert!(matches!(answer(&xrg), Some(JrrAction::Reject)));
    assert_eq!(
        chat(&xrg),
        ["^1You haven't unlocked the XRG yet ^8- your cars: ^3UF1 XFG"]
    );

    // Three points later, XRG is unlocked and ZINC never sends Plc/Mal itself.
    h.zinc.state_mut().set_connected(BOB_UCID, 3);
    let xrg = h.join_req(2, Vehicle::Xrg, None);
    assert!(matches!(answer(&xrg), Some(JrrAction::Spawn)));
    assert!(
        !xrg.packets_sent()
            .any(|p| matches!(p, Packet::Plc(_) | Packet::Mal(_)))
    );

    // Already-spawned players (`nump > 0`) are not join requests; AI and unknown connections spawn.
    let joined = Npl {
        ucid: BOB_UCID,
        plid: PlayerId(6),
        nump: 1,
        cname: Vehicle::Xrg,
        ..Default::default()
    };
    assert!(answer(&h.update(Input::Packet(joined.into()), None)).is_none());
    let ai = Npl {
        ucid: BOB_UCID,
        nump: 0,
        ptype: PlayerType::AI,
        cname: Vehicle::Fxo,
        ..Default::default()
    };
    assert!(matches!(
        answer(&h.update(Input::Packet(ai.into()), None)),
        Some(JrrAction::Spawn)
    ));
    assert!(matches!(
        answer(&h.join_req(9, Vehicle::Fxo, None)),
        Some(JrrAction::Spawn)
    ));
}

#[test]
fn a_track_with_its_own_cars_refuses_the_rest_whatever_the_licence() {
    let mut h = Harness::with_bob("BL3");
    let bl3 =
        Combo::untimed("BL3".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Xfr, Vehicle::Xrg]);
    let fe1 = Combo::untimed("FE1".parse().unwrap());
    h.zinc.state_mut().set_connected(BOB_UCID, 5);

    let modded = h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3));
    assert!(matches!(answer(&modded), Some(JrrAction::Reject)));
    assert_eq!(chat(&modded), ["^1BL3 only allows ^3UF1 XFR XRG"]);

    let ai = Npl {
        ucid: BOB_UCID,
        nump: 0,
        ptype: PlayerType::AI,
        cname: Vehicle::Fxo,
        ..Default::default()
    };
    assert!(matches!(
        answer(&h.update(Input::Packet(ai.into()), Some(&bl3))),
        Some(JrrAction::Reject)
    ));
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Xrg, Some(&bl3))),
        Some(JrrAction::Spawn)
    ));

    // Licence still applies on top of combo restrictions.
    h.zinc.state_mut().set_connected(BOB_UCID, 0);
    let xrg = h.join_req(2, Vehicle::Xrg, Some(&bl3));
    assert!(matches!(answer(&xrg), Some(JrrAction::Reject)));
    assert!(chat(&xrg)[0].contains("haven't unlocked"));

    // Stale director combo from another track does not block joins; open tracks defer to licence.
    let _ = h.feed(Sta {
        track: fe1.track,
        ..Default::default()
    });
    h.zinc.state_mut().set_connected(BOB_UCID, 5);
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3))),
        Some(JrrAction::Spawn)
    ));
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&fe1))),
        Some(JrrAction::Spawn)
    ));
}

#[test]
fn pending_join_request_is_answered_once_driver_loads() {
    let mut h = Harness::with_bob("BL1");
    let _ = h.zinc.state_mut().pending_joins.insert(
        BOB_UCID,
        PendingJoin {
            vehicle: Vehicle::Xrg,
            handicap: Handicap::default(),
            tyres: Default::default(),
        },
    );
    let loaded = h.update(
        Input::Msg(Msg::DriverLoaded {
            ucid: BOB_UCID,
            uname: "bob".into(),
            existing: false,
            result: Ok(Driver {
                points: 3,
                ..Driver::default()
            }),
        }),
        None,
    );
    assert_eq!(h.driver().points, 3);
    assert!(matches!(answer(&loaded), Some(JrrAction::Spawn)));
    assert!(h.zinc.state().pending_joins.is_empty());
}

#[test]
fn a_race_is_recorded_only_once_it_has_results() {
    let mut h = Harness::with_bob("BL1");

    // A race ending before anyone finishes writes nothing.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    h.end_to_practice("BL1");
    assert!(h.records.try_recv().is_err());

    // A yellow before the race doesn't count; one during the race does.
    let yellow = Flg {
        plid: BOB_PLID,
        offon: true,
        flag: FlgType::Yellow,
        ..Default::default()
    };
    let _ = h.feed(yellow.clone());
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(yellow);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    h.end_to_practice("BL1");

    let race = h.records.try_recv().expect("race recorded");
    assert_eq!(
        (race.track.to_string(), race.length),
        ("BL1".into(), RaceLength::Laps(3))
    );
    assert_eq!(race.entries.len(), 1);
    assert_eq!(
        (
            race.entries[0].driver.uname.as_str(),
            race.entries[0].finish_position,
            race.entries[0].points
        ),
        ("bob", Some(1), 1)
    );
    assert_eq!(race.incidents.len(), 1);
    assert_eq!((h.driver().points, h.driver().yellows), (1, 1));
}

#[test]
fn recorded_layout_comes_from_the_director_combo() {
    let mut h = Harness::with_bob("SO6X");
    let combo = Combo::untimed("SO6X".parse().unwrap())
        .layout(Layout::Axload("Park Life Circuit V1".into()));
    let _ = h.feed(Axi {
        lname: Some("stale layout".into()),
        ..Default::default()
    });

    h.start_race("SO6X", Some(&combo));
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    h.end_to_practice("SO6X");

    let race = h.records.try_recv().expect("race recorded");
    assert_eq!(race.layout.as_deref(), Some("Park Life Circuit V1"));
}

#[test]
fn multi_variant_join_requests_enforce_handicap_per_driver() {
    let ladder = Ladder::from_entries([
        (
            0,
            LadderEntry {
                min_safety_rating: None,
                vehicle: Vehicle::Fxo,
                handicap: Handicap::new(0, 25),
                tyres: crate::tyres::TyreChoices::default(),
            },
        ),
        (
            10,
            LadderEntry {
                min_safety_rating: None,
                vehicle: Vehicle::Fxo,
                handicap: Handicap::default(),
                tyres: crate::tyres::TyreChoices::default(),
            },
        ),
    ]);
    let mut h = Harness::new(ladder);
    let as1: Track = "AS1".parse().unwrap();
    let _ = h.feed(Sta {
        track: as1,
        ..Default::default()
    });
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });

    let entry = |id: &str, h_tres, class: Option<&str>| ZincComboEntry {
        min_safety_rating: None,
        zinc_vehicle_id: id.into(),
        vehicle: Vehicle::Fxo,
        handicap: Handicap::new(0, h_tres),
        tyres: crate::tyres::TyreChoices::default(),
        class: class.map(str::to_owned),
    };
    let multi_combo = Combo::untimed(as1)
        .vehicles([Vehicle::Fxo])
        .with_extension(ZincComboMeta {
            min_safety_rating: None,
            combo_id: "aston-cadet".into(),
            safety_mode: SafetyMode::Standard,
            entries: vec![
                entry("fxo3", 25, Some("Class B")),
                entry("fxo", 0, Some("Class A")),
            ],
        });

    // 0 pts driver trying unrestricted FXO -> rejected with garage hint.
    let effects = h.join_req(2, Vehicle::Fxo, Some(&multi_combo));
    assert!(matches!(answer(&effects), Some(JrrAction::Reject)));
    assert!(
        chat(&effects)
            .iter()
            .any(|m| m.contains("25% intake") && m.contains("garage"))
    );

    // Same driver with 25% intake set -> allowed.
    let restricted = Npl {
        ucid: BOB_UCID,
        nump: 0,
        cname: Vehicle::Fxo,
        h_tres: 25,
        ..Default::default()
    };
    assert!(matches!(
        answer(&h.update(Input::Packet(restricted.into()), Some(&multi_combo))),
        Some(JrrAction::Spawn)
    ));

    // 10 pts driver -> unrestricted FXO allowed.
    h.zinc.state_mut().set_connected(BOB_UCID, 10);
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Fxo, Some(&multi_combo))),
        Some(JrrAction::Spawn)
    ));

    // Single-variant combo (fxo3 only): RaceDirector sets IS_HCP, so h_tres = 0 is allowed.
    h.zinc.state_mut().set_connected(BOB_UCID, 0);
    let single_combo = Combo::untimed(as1)
        .vehicles([Vehicle::Fxo])
        .with_extension(ZincComboMeta {
            min_safety_rating: None,
            combo_id: "fxo3-only".into(),
            safety_mode: SafetyMode::Standard,
            entries: vec![entry("fxo3", 25, None)],
        });
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Fxo, Some(&single_combo))),
        Some(JrrAction::Spawn)
    ));
}

#[test]
fn contact_cooldown_merges_bursts_and_incident_cap_forfeits_points() {
    let mut h = Harness::with_bob("BL1");
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);

    let heavy_contact = || Con {
        spclose: ClosingSpeed::from_metres_per_sec(8.0),
        a: ConInfo {
            plid: BOB_PLID,
            ..Default::default()
        },
        b: ConInfo {
            plid: PlayerId(6),
            ..Default::default()
        },
        ..Default::default()
    };

    // Two contacts 500ms apart merge into a single 4x collision.
    let e1 = h.update(Input::Packet(heavy_contact().into()), None);
    h.now += Duration::from_millis(500);
    let e2 = h.update(Input::Packet(heavy_contact().into()), None);
    assert_eq!(h.driver().collisions, 1);
    assert!(chat(&e1).iter().any(|m| m.contains("+4x")));
    assert_eq!(chat(&e2), Vec::<String>::new());

    // Four more separate heavy contacts (>2.5s apart) push bob to 20x (>= 17x cap).
    let (mut saw_warning, mut saw_cap) = (false, false);
    for _ in 0..4 {
        h.now += Duration::from_secs(4);
        let msgs = chat(&h.update(Input::Packet(heavy_contact().into()), None));
        saw_warning |= msgs.iter().any(|m| m.contains("Incident warning"));
        saw_cap |= msgs.iter().any(|m| m.contains("Incident limit reached"));
    }
    assert!(saw_warning && saw_cap);
    assert_eq!(h.driver().collisions, 5);

    // Finishing the race now forfeits the participation point.
    h.now += Duration::from_secs(10);
    let res_effects = h.update(Input::Packet(res(RaceConfirmFlags::CONFIRMED).into()), None);
    assert_eq!(h.driver().points, 0);
    assert!(
        chat(&res_effects)
            .iter()
            .any(|m| m.contains("No points awarded"))
    );
}

#[test]
fn car_selected_hints_locked_and_restricted_vehicles() {
    let ladder = Ladder::from_entries([
        (0, LadderEntry::unrestricted(Vehicle::Uf1)),
        (
            0,
            LadderEntry {
                min_safety_rating: None,
                vehicle: Vehicle::Xfg,
                handicap: Handicap::new(0, 20),
                tyres: crate::tyres::TyreChoices::default(),
            },
        ),
        (4, LadderEntry::unrestricted(Vehicle::Xrt)),
    ]);
    let mut h = Harness::new(ladder);
    h.zinc.state_mut().set_connected(BOB_UCID, 0);
    let mut select = |cname| {
        chat(
            &h.update(
                Input::Packet(
                    Slc {
                        ucid: BOB_UCID,
                        cname,
                        ..Default::default()
                    }
                    .into(),
                ),
                None,
            ),
        )
    };

    assert_eq!(select(Vehicle::Uf1), Vec::<String>::new());
    assert_eq!(
        select(Vehicle::Xfg),
        ["^3XFG ^7requires ^320% intake ^7for your licence (set in garage)"]
    );
    assert_eq!(select(Vehicle::Xrt), ["^1XRT is locked ^8(requires 4 pts)"]);
    assert_eq!(select(Vehicle::Unknown), Vec::<String>::new());
}

#[test]
fn vehicle_sr_gates_joins_and_garage_hints_without_losing_earned_points() {
    let ladder = Ladder::from_entries([
        (0, LadderEntry::unrestricted(Vehicle::Uf1)),
        (
            2,
            LadderEntry {
                vehicle: Vehicle::Xfg,
                handicap: Handicap::default(),
                tyres: crate::tyres::TyreChoices::default(),
                min_safety_rating: Some(300),
            },
        ),
    ]);
    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().ladder = ladder;
    h.zinc.state_mut().set_connected(BOB_UCID, 2);
    let denied = h.join_req(2, Vehicle::Xfg, None);
    assert!(matches!(answer(&denied), Some(JrrAction::Reject)));
    assert!(
        chat(&denied)
            .iter()
            .any(|m| m.contains("requires SR ^33.00") && m.contains("^32.50"))
    );
    let selection = h.feed(Slc {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        ..Default::default()
    });
    assert!(
        chat(&selection)
            .iter()
            .any(|m| m.contains("requires SR ^33.00"))
    );
    assert!(!h.driver().car_list(h.zinc.state().ladder()).contains("XFG"));

    let before = h.driver();
    for (rating, allowed) in [
        (299, false),
        (300, true),
        (301, true),
        (299, false),
        (300, true),
    ] {
        h.zinc
            .state_mut()
            .connected
            .get_mut(&BOB_UCID)
            .unwrap()
            .safety_rating = rating;
        assert_eq!(
            matches!(
                answer(&h.join_req(2, Vehicle::Xfg, None)),
                Some(JrrAction::Spawn)
            ),
            allowed
        );
        assert_eq!(h.driver().points, 2);
    }
    assert_eq!(
        h.driver()
            .unlocked_since(before, h.zinc.state().ladder())
            .count(),
        1
    );

    // SR alone never bypasses the points requirement.
    h.zinc.state_mut().set_connected(BOB_UCID, 1);
    h.zinc
        .state_mut()
        .connected
        .get_mut(&BOB_UCID)
        .unwrap()
        .safety_rating = 499;
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Xfg, None)),
        Some(JrrAction::Reject)
    ));
    // Ungated starters remain driveable at the lowest SR.
    h.zinc
        .state_mut()
        .connected
        .get_mut(&BOB_UCID)
        .unwrap()
        .safety_rating = 0;
    assert!(matches!(
        answer(&h.join_req(2, Vehicle::Uf1, None)),
        Some(JrrAction::Spawn)
    ));
}

#[test]
fn combo_sr_is_enforced_for_all_safety_modes_and_pending_joins() {
    let mut h = Harness::with_bob("BL1");
    for mode in [
        SafetyMode::Standard,
        SafetyMode::Relaxed,
        SafetyMode::Suspended,
    ] {
        let combo = Combo::untimed("BL1".parse().unwrap())
            .vehicles([Vehicle::Uf1])
            .with_extension(ZincComboMeta {
                combo_id: "sr-gated".into(),
                safety_mode: mode,
                min_safety_rating: Some(350),
                entries: vec![ZincComboEntry {
                    zinc_vehicle_id: "uf1".into(),
                    vehicle: Vehicle::Uf1,
                    handicap: Handicap::default(),
                    tyres: crate::tyres::TyreChoices::default(),
                    class: None,
                    min_safety_rating: None,
                }],
            });
        for (rating, allowed) in [(349, false), (350, true)] {
            h.zinc
                .state_mut()
                .connected
                .get_mut(&BOB_UCID)
                .unwrap()
                .safety_rating = rating;
            let reply = h.join_req(2, Vehicle::Uf1, Some(&combo));
            assert_eq!(matches!(answer(&reply), Some(JrrAction::Spawn)), allowed);
            if !allowed {
                assert!(
                    chat(&reply)
                        .iter()
                        .any(|m| m.contains("venue requires SR ^33.50"))
                );
            }
            h.zinc.state_mut().pending_joins.insert(
                BOB_UCID,
                PendingJoin {
                    vehicle: Vehicle::Uf1,
                    handicap: Handicap::default(),
                    tyres: Default::default(),
                },
            );
            let loaded = h.update(
                Input::Msg(Msg::DriverLoaded {
                    ucid: BOB_UCID,
                    uname: "bob".into(),
                    existing: true,
                    result: Ok(Driver {
                        safety_rating: rating,
                        ..Driver::default()
                    }),
                }),
                Some(&combo),
            );
            assert_eq!(matches!(answer(&loaded), Some(JrrAction::Spawn)), allowed);
            assert!(h.zinc.state().pending_joins.is_empty());
        }
        // A director combo for another track must not gate the current track.
        let _ = h.feed(Sta {
            track: "BL2".parse().unwrap(),
            ..Default::default()
        });
        h.zinc
            .state_mut()
            .connected
            .get_mut(&BOB_UCID)
            .unwrap()
            .safety_rating = 0;
        assert!(matches!(
            answer(&h.join_req(2, Vehicle::Uf1, Some(&combo))),
            Some(JrrAction::Spawn)
        ));
        let _ = h.feed(Sta {
            track: "BL1".parse().unwrap(),
            ..Default::default()
        });
    }
}

#[test]
fn active_variant_sr_cannot_be_bypassed_by_another_variant_of_the_same_car() {
    let mut h = Harness::with_bob("BL1");
    // The unrestricted variant is available on the ladder; the active restricted
    // variant has its own SR floor and cannot borrow that access.
    h.zinc.state_mut().ladder = Ladder::from_entries([
        (0, LadderEntry::unrestricted(Vehicle::Fxo)),
        (
            0,
            LadderEntry {
                vehicle: Vehicle::Fxo,
                handicap: Handicap::new(0, 25),
                tyres: crate::tyres::TyreChoices::default(),
                min_safety_rating: Some(300),
            },
        ),
    ]);
    let restricted = ZincComboEntry {
        zinc_vehicle_id: "fxo3".into(),
        vehicle: Vehicle::Fxo,
        handicap: Handicap::new(0, 25),
        tyres: crate::tyres::TyreChoices::default(),
        class: None,
        min_safety_rating: Some(300),
    };
    let unrestricted = ZincComboEntry {
        zinc_vehicle_id: "fxo".into(),
        vehicle: Vehicle::Fxo,
        handicap: Handicap::default(),
        tyres: crate::tyres::TyreChoices::default(),
        class: None,
        min_safety_rating: None,
    };
    for single in [true, false] {
        let entries = if single {
            vec![restricted.clone()]
        } else {
            vec![restricted.clone(), unrestricted.clone()]
        };
        let combo = Combo::untimed("BL1".parse().unwrap())
            .vehicles([Vehicle::Fxo])
            .with_extension(ZincComboMeta {
                combo_id: "variants".into(),
                safety_mode: SafetyMode::Standard,
                min_safety_rating: None,
                entries,
            });
        for (rating, allowed) in [(299, false), (300, true)] {
            h.zinc
                .state_mut()
                .connected
                .get_mut(&BOB_UCID)
                .unwrap()
                .safety_rating = rating;
            let request = Npl {
                ucid: BOB_UCID,
                cname: Vehicle::Fxo,
                h_tres: if single { 0 } else { 25 },
                ..Default::default()
            };
            let reply = h.update(Input::Packet(request.into()), Some(&combo));
            assert_eq!(matches!(answer(&reply), Some(JrrAction::Spawn)), allowed);
        }
        if !single {
            h.zinc
                .state_mut()
                .connected
                .get_mut(&BOB_UCID)
                .unwrap()
                .safety_rating = 0;
            assert!(matches!(
                answer(&h.join_req(2, Vehicle::Fxo, Some(&combo))),
                Some(JrrAction::Spawn)
            ));
        }
    }
}

fn tyre_combo() -> Combo {
    Combo::untimed("BL1".parse().unwrap())
        .vehicles([Vehicle::Xfg])
        .with_extension(ZincComboMeta {
            combo_id: "tyre-test".into(),
            safety_mode: SafetyMode::Standard,
            min_safety_rating: None,
            entries: vec![ZincComboEntry {
                zinc_vehicle_id: "xfg".into(),
                vehicle: Vehicle::Xfg,
                handicap: Handicap::default(),
                class: None,
                min_safety_rating: None,
                tyres: crate::tyres::TyreChoices(vec![
                    insim::insim::TyreCompound::RoadNormal,
                    insim::insim::TyreCompound::RoadSuper,
                ]),
            }],
        })
}

fn tyre_spec(effects: &Effects<Msg>) -> bool {
    effects
        .packets_sent()
        .any(|packet| matches!(packet, Packet::Mst(mst) if mst.msg == "/spec bob"))
}

#[test]
fn tyre_choices_check_every_wheel_on_join_and_allow_mixing() {
    use insim::insim::TyreCompound::{Hybrid, RoadNormal, RoadSuper};
    let mut h = Harness::with_bob("BL1");
    let combo = tyre_combo();
    let mut request = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        tyres: [RoadNormal, RoadSuper, RoadNormal, RoadSuper],
        ..Default::default()
    };
    assert!(matches!(
        answer(&h.feed_with(request.clone(), Some(&combo))),
        Some(JrrAction::Spawn)
    ));
    request.tyres[3] = Hybrid;
    let rejected = h.feed_with(request.clone(), Some(&combo));
    assert!(matches!(answer(&rejected), Some(JrrAction::Reject)));
    assert!(
        chat(&rejected)
            .iter()
            .any(|m| m.contains("RoadNormal, RoadSuper"))
    );
    // Omitting a restriction preserves unrestricted behaviour.
    assert!(matches!(answer(&h.feed(request)), Some(JrrAction::Spawn)));
}

#[test]
fn pit_changes_preserve_unchanged_wheels_and_enforce_compounds() {
    use insim::insim::{
        Pit,
        TyreCompound::{Hybrid, NoChange, RoadNormal, RoadSuper},
    };
    let mut h = Harness::with_bob("BL1");
    let combo = tyre_combo();
    let spawn = Npl {
        ucid: BOB_UCID,
        plid: BOB_PLID,
        nump: 1,
        cname: Vehicle::Xfg,
        tyres: [RoadNormal, RoadNormal, RoadNormal, RoadNormal],
        ..Default::default()
    };
    let _ = h.feed_with(spawn, Some(&combo));
    let legal = h.feed_with(
        Pit {
            plid: BOB_PLID,
            tyres: [NoChange, RoadSuper, NoChange, NoChange],
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(!tyre_spec(&legal));
    let fitted = &h.zinc.state().player_setups[&BOB_PLID].tyres;
    assert_eq!(fitted, &[RoadNormal, RoadSuper, RoadNormal, RoadNormal]);
    let illegal = h.feed_with(
        Pit {
            plid: BOB_PLID,
            tyres: [NoChange, NoChange, Hybrid, NoChange],
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(tyre_spec(&illegal));
    assert!(chat(&illegal).iter().any(|m| m.contains("allows tyres")));
}

#[test]
fn observed_cars_and_new_sessions_recheck_tyre_choices() {
    use insim::insim::TyreCompound::{Hybrid, RoadNormal};
    let mut h = Harness::with_bob("BL1");
    let combo = tyre_combo();
    let spawn = Npl {
        ucid: BOB_UCID,
        plid: BOB_PLID,
        nump: 1,
        cname: Vehicle::Xfg,
        tyres: [Hybrid, RoadNormal, RoadNormal, RoadNormal],
        ..Default::default()
    };
    // Reconnecting to a car already on track enforces the current choices.
    assert!(tyre_spec(&h.feed_with(spawn.clone(), Some(&combo))));
    // A car legally spawned before the combo changed is rechecked at race start.
    let _ = h.feed(spawn);
    let effects = h.feed_with(
        Rst {
            track: "BL1".parse().unwrap(),
            racelaps: RaceLaps::Laps(3),
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(tyre_spec(&effects));
}

#[test]
fn tyre_choices_follow_unlocked_variants_when_combo_is_unrestricted() {
    use insim::insim::TyreCompound::{RoadNormal, RoadSuper};
    let mut restricted = LadderEntry::unrestricted(Vehicle::Xfg);
    restricted.tyres = crate::tyres::TyreChoices(vec![RoadNormal]);
    let ladder = Ladder::from_entries([
        (0, restricted),
        (10, LadderEntry::unrestricted(Vehicle::Xfg)),
    ]);
    let mut h = Harness::new(ladder);
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });
    let req = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        tyres: [RoadSuper, RoadSuper, RoadSuper, RoadSuper],
        ..Default::default()
    };
    assert!(matches!(
        answer(&h.feed(req.clone())),
        Some(JrrAction::Reject)
    ));
    h.zinc.state_mut().set_connected(BOB_UCID, 10);
    assert!(matches!(answer(&h.feed(req)), Some(JrrAction::Spawn)));
}

#[test]
fn pending_joins_keep_tyre_choices_until_licence_loads_and_garage_shows_choices() {
    use insim::insim::TyreCompound::{RoadNormal, RoadSuper};
    let mut entry = LadderEntry::unrestricted(Vehicle::Xfg);
    entry.tyres = crate::tyres::TyreChoices(vec![RoadNormal]);
    let mut h = Harness::new(Ladder::from_entries([(0, entry)]));
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });
    let hint = h.feed(Slc {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        ..Default::default()
    });
    assert!(
        chat(&hint)
            .iter()
            .any(|m| m.contains("allows tyres: ^3RoadNormal"))
    );
    for (tyres, allowed) in [
        ([RoadNormal, RoadNormal, RoadNormal, RoadNormal], true),
        ([RoadNormal, RoadNormal, RoadNormal, RoadSuper], false),
    ] {
        let _ = h.zinc.state_mut().pending_joins.insert(
            BOB_UCID,
            PendingJoin {
                vehicle: Vehicle::Xfg,
                handicap: Handicap::default(),
                tyres,
            },
        );
        let effects = h.update(
            Input::Msg(Msg::DriverLoaded {
                ucid: BOB_UCID,
                uname: "bob".into(),
                existing: true,
                result: Ok(Driver::default()),
            }),
            None,
        );
        assert_eq!(matches!(answer(&effects), Some(JrrAction::Spawn)), allowed);
        assert!(h.zinc.state().pending_joins.is_empty());
    }
}

fn xp_command(h: &mut Harness, ucid: ConnectionId, text: &str) -> Effects<Msg> {
    h.feed(insim::insim::Mso {
        ucid,
        usertype: insim::insim::MsoUserType::Prefix,
        msg: text.into(),
        ..Default::default()
    })
}

#[test]
fn xp_rate_command_requires_admin_and_rejects_invalid_rates() {
    let mut h = Harness::with_bob("BL1");
    let _ = xp_command(&mut h, BOB_UCID, "!xp rate 2");
    assert_eq!(h.zinc.state().xp_rate, 1);
    let status = xp_command(&mut h, ConnectionId(0), "!xp");
    assert!(chat(&status).iter().any(|m| m.contains("XP rate: 1x")));
    for args in [
        "rate 0",
        "rate -1",
        "rate 256",
        "rate 1.5",
        "rate two",
        "rate 2 extra",
        "2",
    ] {
        let effects = xp_command(&mut h, ConnectionId(0), &format!("!xp {args}"));
        assert_eq!(h.zinc.state().xp_rate, 1);
        assert!(!chat(&effects).is_empty(), "invalid arguments: {args}");
    }
    let _ = xp_command(&mut h, ConnectionId(0), "!xp rate 2");
    assert_eq!(h.zinc.state().xp_rate, 2);
    let status = xp_command(&mut h, ConnectionId(0), "!xp rate");
    assert!(chat(&status).iter().any(|m| m.contains("XP rate: 2x")));
    let _ = xp_command(&mut h, ConnectionId(0), "!xp rate 1");
    assert_eq!(h.zinc.state().xp_rate, 1);
}

#[test]
fn xp_rate_is_fixed_at_race_start_and_records_match_live_awards() {
    let mut h = Harness::with_bob("BL1");
    let _ = xp_command(&mut h, ConnectionId(0), "!xp rate 2");
    for (rate_for_next_race, expected_award) in [(1, 2), (2, 1)] {
        h.start_race("BL1", None);
        h.spawn_bob(Vehicle::Uf1);
        let _ = xp_command(
            &mut h,
            ConnectionId(0),
            &format!("!xp rate {rate_for_next_race}"),
        );
        let points_before = h.driver().points;
        let _ = h.feed(Fin {
            plid: BOB_PLID,
            ..Default::default()
        });
        let _ = h.feed(res(RaceConfirmFlags::PENALTY_DT));
        assert_eq!(h.driver().points, points_before);
        let effects = h.feed(res(RaceConfirmFlags::empty()));
        assert!(
            chat(&effects)
                .iter()
                .any(|m| m.contains(&format!("+{expected_award} point")))
        );
        let _ = h.feed(res(RaceConfirmFlags::empty()));
        assert_eq!(h.driver().points, points_before + expected_award);
        h.end_to_practice("BL1");
        let record = h.records.try_recv().expect("race recorded");
        assert_eq!(record.entries[0].points, expected_award);
    }
}

#[test]
fn xp_rate_scales_podium_and_departed_drivers_without_changing_safety() {
    let mut safety_deltas = Vec::new();
    for rate in [1, 2] {
        let mut h = Harness::with_bob("BL1");
        let _ = xp_command(&mut h, ConnectionId(0), &format!("!xp rate {rate}"));
        h.start_race("BL1", None);
        for (index, name) in ["bob", "alice", "charlie"].into_iter().enumerate() {
            let ucid = ConnectionId(u8::try_from(index).unwrap() + 2);
            let plid = PlayerId(u8::try_from(index).unwrap() + 5);
            if index != 0 {
                let _ = h.feed(Ncn {
                    ucid,
                    uname: name.into(),
                    pname: name.into(),
                    ..Default::default()
                });
            }
            let _ = h.feed(Npl {
                ucid,
                plid,
                nump: 1,
                cname: Vehicle::Uf1,
                ..Default::default()
            });
            let _ = h.feed(Fin {
                plid,
                ..Default::default()
            });
            if index == 2 {
                let _ = h.feed(Cnl {
                    ucid,
                    ..Default::default()
                });
            }
            let _ = h.feed(Res {
                plid,
                uname: name.into(),
                resultnum: u8::try_from(index).unwrap(),
                confirm: RaceConfirmFlags::CONFIRMED,
                ..Default::default()
            });
        }
        h.end_to_practice("BL1");
        let mut record = h.records.try_recv().expect("race recorded");
        record.entries.sort_by_key(|e| e.finish_position);
        assert_eq!(
            record.entries.iter().map(|e| e.points).collect::<Vec<_>>(),
            [4 * rate, 3 * rate, 2 * rate]
        );
        assert_eq!(h.driver().points, 4 * rate);
        assert_eq!(h.zinc.state().driver(ConnectionId(3)).points, 3 * rate);
        safety_deltas.push(
            record
                .entries
                .iter()
                .map(|e| e.safety_delta)
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(safety_deltas[0], safety_deltas[1]);
}

#[test]
fn shared_setup_cache_records_variants_and_drops_departed_cars() {
    let mut h = Harness::with_bob("BL1");
    let combo = Combo::untimed("BL1".parse().unwrap()).with_extension(ZincComboMeta {
        combo_id: "variants".into(),
        safety_mode: SafetyMode::Standard,
        min_safety_rating: None,
        entries: [0, 25]
            .into_iter()
            .map(|restriction| ZincComboEntry {
                zinc_vehicle_id: format!("fxo-{restriction}"),
                vehicle: Vehicle::Fxo,
                handicap: Handicap::new(0, restriction),
                tyres: crate::tyres::TyreChoices::default(),
                class: None,
                min_safety_rating: None,
            })
            .collect(),
    });
    for restriction in [25, 0] {
        h.start_race("BL1", Some(&combo));
        let _ = h.feed_with(
            Npl {
                ucid: BOB_UCID,
                plid: BOB_PLID,
                nump: 1,
                cname: Vehicle::Fxo,
                h_tres: restriction,
                ..Default::default()
            },
            Some(&combo),
        );
        let _ = h.feed(Fin {
            plid: BOB_PLID,
            ..Default::default()
        });
        let _ = h.feed(res(RaceConfirmFlags::empty()));
        h.end_to_practice("BL1");
        let record = h.records.try_recv().expect("race recorded");
        assert_eq!(
            record.entries[0].zinc_vehicle_id,
            Some(format!("fxo-{restriction}"))
        );
        // Active-car setup survives session changes for tyre rechecks.
        assert_eq!(h.zinc.state().player_setups[&BOB_PLID].h_tres, restriction);
        let _ = h.feed(insim::insim::Pll {
            plid: BOB_PLID,
            ..Default::default()
        });
        assert!(!h.zinc.state().player_setups.contains_key(&BOB_PLID));
    }
}
