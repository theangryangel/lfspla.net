use std::time::{Duration, Instant};

use insim::{
    Packet,
    core::{speed::ClosingSpeed, track::Track, vehicle::Vehicle},
    identifiers::PlayerId,
    insim::{
        Axi, Cnl, Con, ConInfo, Fin, Flg, FlgType, JrrAction, Lap, Mso, MsoUserType, Ncn, Npl, Pit,
        PlayerType, Pll, RaceConfirmFlags, RaceLaps, Res, Rst, Sta, TinyType, TyreCompound, Vtn,
        VtnAction,
    },
};
use insim_extra::{
    director::{
        DirectorConfig, DirectorEvent, DirectorPhase, DirectorStatus, Handicap, Layout, NextStage,
        PracticeEnded, RaceEnded, Ready,
    },
    kitcar::{Input, Service},
    world::World,
};
use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::{
    models::entry::EntryStatus,
    race_length::RaceLength,
    safety::SafetyMode,
    services::{
        record::RaceRecord,
        server::rotation::{ZincCombo, ZincComboEntry, ZincComboMeta},
    },
    tyres::TyreChoices,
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
    fn new() -> Self {
        let (store, records) = Store::recording();
        Self {
            zinc: router(Zinc::new().with_store(store)),
            world: World::new(),
            records,
            now: Instant::now(),
        }
    }

    fn with_bob(track: &str) -> Self {
        let mut h = Self::new();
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

    fn feed_with(&mut self, packet: impl Into<Packet>, combo: Option<&ZincCombo>) -> Effects<Msg> {
        if let Some(combo) = combo {
            self.zinc.state_mut().active_combo = Some(combo.clone());
        }
        let packet = packet.into();
        let events = self.world.apply(&packet).events;
        let cx = make_cx(&self.world, self.now, combo);
        let mut effects = self.zinc.update(Input::Packet(packet), &cx);
        for event in events {
            effects = effects.and(self.zinc.update(Input::World(event), &cx));
        }
        effects
    }

    fn start_race(&mut self, track: &str, combo: Option<&ZincCombo>) {
        let _ = self.feed_with(
            Rst {
                track: track.parse().unwrap(),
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

    fn update(&mut self, input: Input<Msg>, combo: Option<&ZincCombo>) -> Effects<Msg> {
        if let Some(combo) = combo {
            self.zinc.state_mut().active_combo = Some(combo.clone());
        }
        let cx = make_cx(&self.world, self.now, combo);
        self.zinc.update(input, &cx)
    }

    fn join_req(&mut self, ucid: u8, car: Vehicle, combo: Option<&ZincCombo>) -> Effects<Msg> {
        let req = Npl {
            ucid: ConnectionId(ucid),
            nump: 0,
            cname: car,
            ..Default::default()
        };
        self.update(Input::Packet(req.into()), combo)
    }

    fn chat_cmd(&mut self, ucid: ConnectionId, text: &str) -> Effects<Msg> {
        self.feed(Mso {
            ucid,
            usertype: MsoUserType::Prefix,
            msg: text.into(),
            ..Default::default()
        })
    }
}

fn make_cx<'a>(world: &'a World, now: Instant, combo: Option<&'a ZincCombo>) -> Context<'a> {
    let cx = Context::new(world, now);
    match combo {
        Some(combo) => cx.with_director(DirectorStatus {
            phase: if world.session().is_none() {
                DirectorPhase::Ready {
                    next: NextStage::Race,
                }
            } else {
                DirectorPhase::Racing { grace_until: None }
            },
            config: Some(&combo.config),
            rounds: None,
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

fn assert_spawns(effects: &Effects<Msg>) {
    assert!(
        matches!(answer(effects), Some(JrrAction::Spawn)),
        "expected Spawn, got {:?}",
        answer(effects)
    );
}

fn assert_rejects(effects: &Effects<Msg>) {
    assert!(
        matches!(answer(effects), Some(JrrAction::Reject)),
        "expected Reject, got {:?}",
        answer(effects)
    );
}

fn combo_entry(id: i64, vehicle: Vehicle, class: Option<&str>) -> ZincComboEntry {
    ZincComboEntry {
        class: class.map(str::to_owned),
        ..ZincComboEntry::unrestricted(id, vehicle)
    }
}

fn combo_meta(id: &str, entries: Vec<ZincComboEntry>) -> ZincComboMeta {
    ZincComboMeta {
        combo_id: id.into(),
        display_name: id.into(),
        author: None,
        safety_mode: SafetyMode::Standard,
        entries,
    }
}

fn zinc_combo(config: DirectorConfig, meta: ZincComboMeta) -> ZincCombo {
    ZincCombo { config, meta }
}

fn named_combo(track: Track, name: &str) -> ZincCombo {
    let mut meta = combo_meta(&track.to_string().to_lowercase(), Vec::new());
    meta.display_name = name.into();
    ZincCombo {
        config: DirectorConfig::untimed(track),
        meta,
    }
}

fn speced_bob(effects: &Effects<Msg>) -> bool {
    effects
        .packets_sent()
        .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/spec bob"))
}

#[test]
fn clean_results_award_points() {
    let mut h = Harness::with_bob("BL1");
    h.spawn_bob(Vehicle::Uf1);

    // Outside a race, even a confirmed Res earns nothing.
    assert!(
        h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None)
            .is_empty()
    );

    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    for invalid in [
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
    ] {
        assert!(h.update(Input::Packet(invalid.into()), None).is_empty());
    }
    assert_eq!(h.driver().points, 0);

    // Duplicate Res in the same race awards only once, when the race ends.
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    assert!(h.feed(res(RaceConfirmFlags::empty())).is_empty());
    assert!(h.feed(res(RaceConfirmFlags::empty())).is_empty());
    assert_eq!(h.driver().points, 0);
    h.end_to_practice("BL1");
    assert_eq!(h.driver().points, 1);
}

#[test]
fn incidents_count_only_while_racing_merge_bursts_and_forfeit_points_at_cap() {
    let mut h = Harness::with_bob("BL1");
    let yellow = |offon| Flg {
        plid: BOB_PLID,
        offon,
        flag: FlgType::Yellow,
        ..Default::default()
    };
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

    // Lobby: nothing counts.
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.update(Input::Packet(yellow(true).into()), None);
    let _ = h.update(Input::Packet(heavy_contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), (0, 0));

    // Racing solo: yellow flags don't count when you're the only car on track.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.update(Input::Packet(yellow(true).into()), None);
    assert_eq!(h.driver().yellows, 0);

    // With another car on track: raised yellow counts, lowered doesn't; rapid contact bursts merge.
    let _ = h.feed(Npl {
        ucid: ConnectionId(3),
        plid: PlayerId(6),
        cname: Vehicle::Uf1,
        nump: 2,
        ..Default::default()
    });
    let _ = h.update(Input::Packet(yellow(true).into()), None);
    let _ = h.update(Input::Packet(yellow(false).into()), None);
    let _ = h.update(Input::Packet(heavy_contact().into()), None);
    h.now += Duration::from_millis(500);
    let _ = h.update(Input::Packet(heavy_contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), (1, 1));

    // Push past the 17x incident cap -> finish points forfeited.
    for _ in 0..4 {
        h.now += Duration::from_secs(4);
        let _ = h.update(Input::Packet(heavy_contact().into()), None);
    }
    let _ = h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None);
    assert_eq!(h.driver().points, 0);

    // After finishing, further flags/contacts don't count.
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let before = (h.driver().yellows, h.driver().collisions);
    let _ = h.update(Input::Packet(yellow(true).into()), None);
    h.now += Duration::from_secs(4);
    let _ = h.update(Input::Packet(heavy_contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), before);
}

#[test]
fn joins_enforce_venue_cars_and_mismatched_tracks() {
    let mut h = Harness::with_bob("BL1");
    let bl1 = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([
            Vehicle::Uf1,
            Vehicle::Xrg,
            Vehicle::Fxo,
        ]),
        combo_meta(
            "bl1",
            vec![
                combo_entry(1, Vehicle::Uf1, None),
                combo_entry(2, Vehicle::Xrg, None),
                combo_entry(3, Vehicle::Fxo, None),
            ],
        ),
    );

    // Any configured combo vehicle is allowed regardless of points; unconfigured cars rejected.
    assert_spawns(&h.join_req(2, Vehicle::Uf1, Some(&bl1)));
    assert_spawns(&h.join_req(2, Vehicle::Xrg, Some(&bl1)));
    assert_rejects(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl1)));

    let ai = Npl {
        ucid: BOB_UCID,
        nump: 0,
        ptype: PlayerType::AI,
        cname: Vehicle::Fxo,
        ..Default::default()
    };
    assert_spawns(&h.update(Input::Packet(ai.clone().into()), Some(&bl1)));
    assert_spawns(&h.join_req(9, Vehicle::Fxo, Some(&bl1)));

    // Combo car restrictions block unconfigured vehicles (including AI) and mismatched tracks.
    let bl3 = zinc_combo(
        DirectorConfig::untimed("BL3".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Xrg]),
        combo_meta(
            "bl3",
            vec![
                combo_entry(1, Vehicle::Uf1, None),
                combo_entry(2, Vehicle::Xrg, None),
            ],
        ),
    );
    let _ = h.feed(Sta {
        track: bl3.config.track,
        ..Default::default()
    });
    assert_rejects(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3)));
    assert_rejects(&h.update(Input::Packet(ai.into()), Some(&bl3)));
    assert_spawns(&h.join_req(2, Vehicle::Xrg, Some(&bl3)));

    let _ = h.feed(Sta {
        track: "FE1".parse().unwrap(),
        ..Default::default()
    });
    assert_rejects(&h.join_req(2, Vehicle::Xrg, Some(&bl3)));
}

#[test]
fn handicap_variants_enforce_setup() {
    let fxo3 = ZincComboEntry {
        handicap: Handicap::new(0, 25),
        class: Some("Class B".into()),
        ..ZincComboEntry::unrestricted(10, Vehicle::Fxo)
    };
    let fxo = combo_entry(11, Vehicle::Fxo, Some("Class A"));
    let mut h = Harness::with_bob("AS1");
    let as1: Track = "AS1".parse().unwrap();

    let multi = zinc_combo(
        DirectorConfig::untimed(as1).vehicles([Vehicle::Fxo]),
        combo_meta("aston-cadet", vec![fxo3.clone(), fxo]),
    );
    let single = zinc_combo(
        DirectorConfig::untimed(as1).vehicles([Vehicle::Fxo]),
        combo_meta("aston-cadet", vec![fxo3]),
    );

    let restricted = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        h_tres: 25,
        ..Default::default()
    };
    // Multi-variant combo allows both unrestricted and restricted setups.
    assert_spawns(&h.join_req(2, Vehicle::Fxo, Some(&multi)));
    assert_spawns(&h.update(Input::Packet(restricted.clone().into()), Some(&multi)));

    // Single-variant restricted combo enforces the 25% intake floor (and allows stricter).
    assert_rejects(&h.join_req(2, Vehicle::Fxo, Some(&single)));
    assert_spawns(&h.update(Input::Packet(restricted.into()), Some(&single)));
    let stricter = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        h_tres: 30,
        ..Default::default()
    };
    assert_spawns(&h.update(Input::Packet(stricter.into()), Some(&single)));
}

#[test]
fn cars_dialog_flattens_single_and_multi_class_combos() {
    let mut h = Harness::with_bob("BL1");
    let single = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta(
            "bl1-beginner",
            vec![combo_entry(1, Vehicle::Uf1, Some("Beginner"))],
        ),
    );
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    h.zinc.state_mut().active_combo = Some(single.clone());
    let cx = make_cx(&h.world, h.now, Some(&single));
    let page = h.zinc.state().cars_page(BOB_UCID, &cx).unwrap();
    assert_eq!(page.class.as_deref(), Some("Beginner"));
    assert_eq!(page.rows.len(), 1);

    let multi = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Xrg]),
        combo_meta(
            "bl1-multi",
            vec![
                combo_entry(1, Vehicle::Uf1, Some("Beginner")),
                combo_entry(2, Vehicle::Xrg, Some("TB3")),
            ],
        ),
    );
    h.zinc.state_mut().active_combo = Some(multi.clone());
    let cx = make_cx(&h.world, h.now, Some(&multi));
    let page = h.zinc.state().cars_page(BOB_UCID, &cx).unwrap();
    assert_eq!(page.class, None);
    assert_eq!(page.rows.len(), 2);
}

#[test]
fn tyre_restrictions_enforced_on_join_pit_and_session_start() {
    use TyreCompound::{Hybrid, NoChange, RoadNormal, RoadSuper};

    let mut h = Harness::with_bob("BL1");
    let mut entry = ZincComboEntry::unrestricted(1, Vehicle::Xfg);
    entry.tyres = TyreChoices(vec![RoadNormal, RoadSuper]);
    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Xfg]),
        combo_meta("tyre-test", vec![entry]),
    );

    // Mixing permitted compounds is legal; any disallowed wheel rejects join.
    let mut req = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        tyres: [RoadNormal, RoadSuper, RoadNormal, RoadSuper],
        ..Default::default()
    };
    assert_spawns(&h.feed_with(req.clone(), Some(&combo)));
    req.tyres[3] = Hybrid;
    assert_rejects(&h.feed_with(req, Some(&combo)));

    // Pit stops merge unchanged wheels and /spec illegal compounds.
    let spawn = Npl {
        ucid: BOB_UCID,
        plid: BOB_PLID,
        nump: 1,
        cname: Vehicle::Xfg,
        tyres: [RoadNormal, RoadNormal, RoadNormal, RoadNormal],
        ..Default::default()
    };
    let _ = h.feed_with(spawn, Some(&combo));
    let legal_pit = h.feed_with(
        Pit {
            plid: BOB_PLID,
            tyres: [NoChange, RoadSuper, NoChange, NoChange],
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(!speced_bob(&legal_pit));
    assert_eq!(
        h.zinc.state().guard.setups()[&BOB_PLID].tyres,
        [RoadNormal, RoadSuper, RoadNormal, RoadNormal]
    );
    let illegal_pit = h.feed_with(
        Pit {
            plid: BOB_PLID,
            tyres: [NoChange, NoChange, Hybrid, NoChange],
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(speced_bob(&illegal_pit));

    // New race sessions recheck cars already on track.
    let recheck = h.feed_with(
        Rst {
            track: "BL1".parse().unwrap(),
            racelaps: RaceLaps::Laps(3),
            ..Default::default()
        },
        Some(&combo),
    );
    assert!(speced_bob(&recheck));
}

#[test]
fn disqualified_results_do_not_keep_provisional_winning_positions() {
    for penalty in [
        RaceConfirmFlags::DID_NOT_PIT,
        RaceConfirmFlags::PENALTY_DT,
        RaceConfirmFlags::PENALTY_SG,
    ] {
        for departed in [false, true] {
            let mut h = Harness::with_bob("BL1");
            h.start_race("BL1", None);
            h.spawn_bob(Vehicle::Uf1);
            let _ = h.feed(Fin {
                plid: BOB_PLID,
                ..Default::default()
            });
            if departed {
                let _ = h.feed(Cnl {
                    ucid: BOB_UCID,
                    ..Default::default()
                });
            }
            let _ = h.feed(res(penalty));
            let _ = h.feed(Ncn {
                ucid: ConnectionId(3),
                uname: "alice".into(),
                ..Default::default()
            });
            let _ = h.feed(Npl {
                ucid: ConnectionId(3),
                plid: PlayerId(6),
                nump: 1,
                cname: Vehicle::Uf1,
                ..Default::default()
            });
            let _ = h.feed(Fin {
                plid: PlayerId(6),
                ..Default::default()
            });
            let _ = h.feed(Res {
                plid: PlayerId(6),
                uname: "alice".into(),
                confirm: RaceConfirmFlags::CONFIRMED,
                ..Default::default()
            });
            h.end_to_practice("BL1");

            let record = h.records.try_recv().expect("race recorded");
            let bob = record
                .entries
                .iter()
                .find(|e| e.driver.uname == "bob")
                .unwrap();
            assert_eq!(bob.status, EntryStatus::Dnf);
            assert_eq!(bob.finish_position, None);
            assert_eq!(bob.class_position, None);
            assert_eq!(bob.race_time, None);
            assert_eq!(bob.confirm, Some(RaceConfirmFlags::CONFIRMED | penalty));
            assert_eq!(bob.points, 0);

            let alice = record
                .entries
                .iter()
                .find(|e| e.driver.uname == "alice")
                .unwrap();
            assert_eq!(alice.status, EntryStatus::Finished);
            assert_eq!(alice.finish_position, Some(1));
            assert_eq!(alice.points, 4);
        }
    }
}

#[test]
fn race_with_only_disqualified_finishers_is_not_recorded() {
    let mut h = Harness::with_bob("BL1");
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::DID_NOT_PIT));
    h.end_to_practice("BL1");
    assert!(h.records.try_recv().is_err());
}

#[test]
fn race_recording_tracks_results_layout_variants_and_departed_drivers() {
    let mut h = Harness::with_bob("SO6X");

    // A race ending with no classified results writes nothing.
    h.start_race("SO6X", None);
    h.spawn_bob(Vehicle::Uf1);
    h.end_to_practice("SO6X");
    assert!(h.records.try_recv().is_err());

    // Layout comes from the active combo (ignoring stale Axi); setup cache maps variants and clears on Pll.
    let combo = zinc_combo(
        DirectorConfig::untimed("SO6X".parse().unwrap())
            .layout(Layout::Axload("Park Life Circuit V1".into())),
        combo_meta(
            "park-life",
            vec![ZincComboEntry {
                handicap: Handicap::new(0, 25),
                ..ZincComboEntry::unrestricted(42, Vehicle::Fxo)
            }],
        ),
    );
    let _ = h.feed(Axi {
        lname: Some("stale layout".into()),
        ..Default::default()
    });

    h.start_race("SO6X", Some(&combo));
    let _ = h.feed_with(
        Npl {
            ucid: BOB_UCID,
            plid: BOB_PLID,
            nump: 1,
            cname: Vehicle::Fxo,
            h_tres: 25,
            ..Default::default()
        },
        Some(&combo),
    );
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    // Bob disconnects before Res arrives; he still gets the point in the race record.
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    h.end_to_practice("SO6X");

    let race = h.records.try_recv().expect("race recorded");
    assert_eq!(race.length, RaceLength::Laps(3));
    assert_eq!(race.layout.as_deref(), Some("Park Life Circuit V1"));
    assert_eq!(race.entries[0].zinc_vehicle_id, Some(42));
    assert_eq!(race.entries[0].points, 1);

    let _ = h.feed(Pll {
        plid: BOB_PLID,
        ..Default::default()
    });
    assert!(!h.zinc.state().guard.setups().contains_key(&BOB_PLID));
}

#[test]
fn xp_rate_command_and_podium_scaling() {
    let mut h = Harness::with_bob("BL1");

    // Non-admin and invalid rates are ignored.
    let _ = h.chat_cmd(BOB_UCID, "!xp rate 2");
    assert_eq!(h.zinc.state().xp_rate, 1);
    for invalid in ["rate 0", "rate 256", "rate two", "2"] {
        let _ = h.chat_cmd(ConnectionId(0), &format!("!xp {invalid}"));
        assert_eq!(h.zinc.state().xp_rate, 1);
    }

    // Set 2x before race start, then change back to 1x mid-race; race must still use 2x.
    let _ = h.chat_cmd(ConnectionId(0), "!xp rate 2");
    h.start_race("BL1", None);
    let _ = h.chat_cmd(ConnectionId(0), "!xp rate 1");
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
        [8, 6, 4]
    );
    assert_eq!(h.driver().points, 8);
    assert_eq!(h.zinc.state().driver(ConnectionId(3)).points, 6);
}

#[test]
fn join_request_rejected_while_director_is_setting_up() {
    let mut h = Harness::with_bob("KY1X");
    let combo = zinc_combo(
        DirectorConfig::untimed("KY1X".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta("ky1x", vec![combo_entry(1, Vehicle::Uf1, None)]),
    );
    h.zinc.state_mut().active_combo = Some(combo.clone());
    let req = Npl {
        ucid: BOB_UCID,
        nump: 0,
        cname: Vehicle::Uf1,
        ..Default::default()
    };

    let cx_setting_up = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::SettingUp,
        config: Some(&combo.config),
        rounds: None,
    });
    assert_rejects(
        &h.zinc
            .update(Input::Packet(req.clone().into()), &cx_setting_up),
    );

    h.start_race("KY1X", Some(&combo));
    let cx_racing = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::Racing { grace_until: None },
        config: Some(&combo.config),
        rounds: None,
    });
    assert_spawns(&h.zinc.update(Input::Packet(req.clone().into()), &cx_racing));

    h.zinc.state_mut().set_loading_combo(true);
    assert_rejects(&h.zinc.update(Input::Packet(req.into()), &cx_racing));
}

#[test]
fn startup_players_loaded_hydrates_setups_and_enforces_tyres() {
    let mut h = Harness::with_bob("BL1");
    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta(
            "bl1",
            vec![ZincComboEntry {
                tyres: TyreChoices(vec![TyreCompound::RoadNormal]),
                ..ZincComboEntry::unrestricted(1, Vehicle::Uf1)
            }],
        ),
    );
    let npl = Npl {
        ucid: BOB_UCID,
        plid: BOB_PLID,
        nump: 1,
        cname: Vehicle::Uf1,
        tyres: [
            TyreCompound::R1,
            TyreCompound::R1,
            TyreCompound::R1,
            TyreCompound::R1,
        ],
        ..Default::default()
    };
    let effects = h.update(Input::Msg(Msg::PlayersLoaded(Ok(vec![npl]))), Some(&combo));
    assert!(h.zinc.state().guard.setups().contains_key(&BOB_PLID));
    assert!(speced_bob(&effects));
}

#[test]
fn round_votes_enforce_eligibility_expiry_and_round_isolation() {
    let mut h = Harness::with_bob("BL1");
    let vote = |h: &mut Harness, ucid, round, up| {
        let _ = h.update(Input::Msg(Msg::Vote { ucid, round, up }), None);
    };

    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);

    // Can't vote before a confirmed result.
    let round1 = h.zinc.state().race.as_ref().unwrap().vote_round();
    vote(&mut h, BOB_UCID, round1, true);
    assert!(h.zinc.state().round_vote(&h.world, BOB_UCID).is_none());

    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    assert_eq!(
        h.zinc.state().round_vote(&h.world, BOB_UCID),
        Some((round1, None))
    );

    // First vote locks in; spectator and duplicate votes are ignored; vote survives Pll/Cnl.
    vote(&mut h, BOB_UCID, round1, false);
    let _ = h.feed(Ncn {
        ucid: ConnectionId(3),
        uname: "spectator".into(),
        ..Default::default()
    });
    vote(&mut h, ConnectionId(3), round1, true);
    vote(&mut h, BOB_UCID, round1, true);
    let _ = h.feed(Pll {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    h.end_to_practice("BL1");
    let recorded = h.records.try_recv().unwrap();
    assert_eq!((recorded.upvotes, recorded.downvotes), (0, 1));

    // Next round: stale round IDs are ignored, and votes after the 20s window are ignored.
    h.start_race("BL1", None);
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    let (round2, deadline) = h
        .zinc
        .state()
        .vote_prompt(&make_cx(&h.world, h.now, None), BOB_UCID)
        .unwrap();
    vote(&mut h, BOB_UCID, round1, true);
    assert_eq!(
        h.zinc.state().round_vote(&h.world, BOB_UCID),
        Some((round2, None))
    );

    h.now = deadline;
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    assert!(
        h.zinc
            .state()
            .vote_prompt(&make_cx(&h.world, h.now, None), BOB_UCID)
            .is_none()
    );
    vote(&mut h, BOB_UCID, round2, true);
    h.end_to_practice("BL1");
    let recorded = h.records.try_recv().unwrap();
    assert_eq!((recorded.upvotes, recorded.downvotes), (0, 0));
}

#[test]
fn director_rotation_and_error_retries() {
    let mut h = Harness::with_bob("BL1");
    let current = named_combo("BL1".parse().unwrap(), "Blackwood GP");
    let next = named_combo("SO1".parse().unwrap(), "South City Classic");
    h.zinc.state_mut().active_combo = Some(current);

    // DirectorEvent::Ready announces once and deduplicates repeats.
    let ready = h.update(
        Input::Director(DirectorEvent::Ready(Ready {
            next: NextStage::Race,
        })),
        None,
    );
    assert!(ready.packets_sent().any(|p| matches!(p, Packet::Mtc(_))));
    let ready_again = h.update(
        Input::Director(DirectorEvent::Ready(Ready {
            next: NextStage::Race,
        })),
        None,
    );
    assert!(ready_again.packets_sent().next().is_none());

    // Non-final RaceEnded does not rotate.
    let mid = h.update(
        Input::Director(DirectorEvent::RaceEnded(RaceEnded {
            round: 1,
            total: Some(2),
        })),
        None,
    );
    assert!(mid.director_commands().next().is_none());

    // RotateLoaded(Ok) applies the new combo; manual errors don't retry, automatic errors do.
    let cx = make_cx(&h.world, h.now, None);
    let ok = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: None,
            result: Ok(Box::new(next)),
        }),
        &cx,
    );
    assert!(ok.director_commands().any(
        |cmd| matches!(cmd, DirectorCommand::Apply(cfg) if cfg.track == "SO1".parse().unwrap())
    ));
    assert_eq!(
        h.zinc.state().active_combo.as_ref().unwrap().config.track,
        "SO1".parse().unwrap()
    );

    let manual_err = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: Some(ConnectionId(0)),
            result: Err("unknown combo".into()),
        }),
        &cx,
    );
    assert_eq!(manual_err.timers().count(), 0);

    let auto_err = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: None,
            result: Err("db blip".into()),
        }),
        &cx,
    );
    assert_eq!(auto_err.timers().count(), 1);
}

#[test]
fn session_ending_into_lobby_rotates_to_next_combo() {
    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().rotation = Some(DbRotation::new(
        sea_orm::DatabaseConnection::default(),
        Duration::from_secs(30),
        Duration::from_secs(120),
    ));
    let combo = named_combo("BL1".parse().unwrap(), "Blackwood GP");
    h.zinc.state_mut().active_combo = Some(combo.clone());

    // In-session stage transitions (practice -> race, race 1/2 -> race 2/2 via /restart)
    // do not have a lobby track and do not rotate.
    h.start_race("BL1", Some(&combo));
    let _ = h.update(
        Input::Director(DirectorEvent::PracticeEnded(PracticeEnded)),
        Some(&combo),
    );
    let _ = h.update(
        Input::Director(DirectorEvent::RaceEnded(RaceEnded {
            round: 1,
            total: Some(2),
        })),
        Some(&combo),
    );
    assert!(!h.zinc.state().loading_combo);

    // Ending into the lobby (e.g. vote to end on race 1/2, or final round /end) rotates.
    let _ = h.feed_with(
        Sta {
            track: "BL1".parse().unwrap(),
            ..Default::default()
        },
        Some(&combo),
    );
    let _ = h.update(
        Input::Director(DirectorEvent::RaceEnded(RaceEnded {
            round: 1,
            total: Some(2),
        })),
        Some(&combo),
    );
    assert!(h.zinc.state().loading_combo);

    // Practice ending into the lobby (e.g. vote to end during practice) also rotates.
    h.zinc.state_mut().set_loading_combo(false);
    let _ = h.update(
        Input::Director(DirectorEvent::PracticeEnded(PracticeEnded)),
        Some(&combo),
    );
    assert!(h.zinc.state().loading_combo);
}

#[test]
fn still_racing_entrants_classify_behind_finishers() {
    let mut h = Harness::with_bob("BL1");
    for (ucid, uname) in [
        (ConnectionId(3), "alice"),
        (ConnectionId(4), "carol"),
        (ConnectionId(5), "dave"),
        (ConnectionId(6), "eve"),
    ] {
        let _ = h.feed(Ncn {
            ucid,
            uname: uname.into(),
            pname: uname.into(),
            ..Default::default()
        });
    }

    // Nobody crossing the line still discards the race even with laps completed.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Lap {
        plid: BOB_PLID,
        lapsdone: 2,
        ltime: Duration::from_secs(60),
        ..Default::default()
    });
    h.end_to_practice("BL1");
    assert!(h.records.try_recv().is_err());

    // With a real finisher, still-racing entrants with >=1 lap classify behind them by laps_done;
    // spectated (Pll) and 0-lap entrants stay DNF.
    h.start_race("BL1", None);
    for (ucid, plid) in [
        (BOB_UCID, BOB_PLID),
        (ConnectionId(3), PlayerId(6)),
        (ConnectionId(4), PlayerId(7)),
        (ConnectionId(5), PlayerId(8)),
        (ConnectionId(6), PlayerId(9)),
    ] {
        let _ = h.feed(Npl {
            ucid,
            plid,
            nump: 1,
            cname: Vehicle::Uf1,
            ..Default::default()
        });
    }
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        lapsdone: 3,
        ..Default::default()
    });
    let _ = h.feed(Res {
        plid: BOB_PLID,
        uname: "bob".into(),
        lapsdone: 3,
        resultnum: 0,
        confirm: RaceConfirmFlags::CONFIRMED,
        ..Default::default()
    });
    for (plid, lapsdone) in [(PlayerId(6), 2), (PlayerId(7), 1), (PlayerId(8), 2)] {
        let _ = h.feed(Lap {
            plid,
            lapsdone,
            ltime: Duration::from_secs(60),
            ..Default::default()
        });
    }
    let _ = h.feed(Pll {
        plid: PlayerId(8),
        ..Default::default()
    });
    h.end_to_practice("BL1");

    let record = h.records.try_recv().expect("race recorded");
    let summary = |name: &str| {
        let e = record
            .entries
            .iter()
            .find(|e| e.driver.uname == name)
            .unwrap();
        (e.status, e.finish_position, e.points)
    };
    assert_eq!(summary("bob"), (EntryStatus::Finished, Some(1), 4));
    assert_eq!(summary("alice"), (EntryStatus::Finished, Some(2), 3));
    assert_eq!(summary("carol"), (EntryStatus::Finished, Some(3), 2));
    assert_eq!(summary("dave"), (EntryStatus::Dnf, None, 0));
    assert_eq!(summary("eve"), (EntryStatus::Dnf, None, 0));
}

#[test]
fn lobby_vote_resolves_on_all_voted_disconnect_and_timeout() {
    let mut h = Harness::with_bob("BL1");
    let _ = h.feed(Ncn {
        ucid: ConnectionId(3),
        uname: "alice".into(),
        pname: "Alice".into(),
        ..Default::default()
    });
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let ballot = || {
        vec![
            named_combo("AS1".parse().unwrap(), "Aston Cadet"),
            named_combo("FE1".parse().unwrap(), "Fern Bay Club"),
        ]
    };

    // Changing vote + early finish once every connected player has voted.
    let _ = h.update(Input::Msg(Msg::BallotLoaded(Ok(ballot()))), None);
    let _ = h.update(
        Input::Msg(Msg::LobbyVote {
            ucid: ConnectionId(2),
            option: 0,
        }),
        None,
    );
    let _ = h.update(
        Input::Msg(Msg::LobbyVote {
            ucid: ConnectionId(2),
            option: 1,
        }),
        None,
    );
    let finished = h.update(
        Input::Msg(Msg::LobbyVote {
            ucid: ConnectionId(3),
            option: 1,
        }),
        None,
    );
    assert!(h.zinc.state().lobby_vote().is_none());
    assert_eq!(
        h.zinc
            .state()
            .active_combo
            .as_ref()
            .map(ZincCombo::display_name),
        Some("Fern Bay Club")
    );
    assert!(
        finished
            .director_commands()
            .any(|cmd| matches!(cmd, DirectorCommand::Apply(_)))
    );

    // Timeout with 0 votes picks one of the ballot options and clears the vote.
    let _ = h.update(Input::Msg(Msg::BallotLoaded(Ok(ballot()))), None);
    let timed_out = h.update(Input::Msg(Msg::LobbyVoteEnded), None);
    assert!(h.zinc.state().lobby_vote().is_none());
    assert!(matches!(
        h.zinc
            .state()
            .active_combo
            .as_ref()
            .map(ZincCombo::display_name),
        Some("Aston Cadet" | "Fern Bay Club")
    ));
    assert!(
        timed_out
            .director_commands()
            .any(|cmd| matches!(cmd, DirectorCommand::Apply(_)))
    );

    // Last non-voter disconnecting triggers early finish immediately.
    let _ = h.update(Input::Msg(Msg::BallotLoaded(Ok(ballot()))), None);
    let _ = h.update(
        Input::Msg(Msg::LobbyVote {
            ucid: ConnectionId(2),
            option: 0,
        }),
        None,
    );
    let left = h.feed(Cnl {
        ucid: ConnectionId(3),
        ..Default::default()
    });
    assert!(h.zinc.state().lobby_vote().is_none());
    assert_eq!(
        h.zinc
            .state()
            .active_combo
            .as_ref()
            .map(ZincCombo::display_name),
        Some("Aston Cadet")
    );
    assert!(
        left.director_commands()
            .any(|cmd| matches!(cmd, DirectorCommand::Apply(_)))
    );
}

#[test]
fn startup_mid_session_ends_to_lobby_then_starts_vote() {
    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().rotation = Some(DbRotation::new(
        sea_orm::DatabaseConnection::default(),
        Duration::from_secs(30),
        Duration::from_secs(120),
    ));
    // Server is mid-race when ZINC connects (no active_combo yet).
    h.start_race("BL1", None);
    let effects = h.update(Input::Started, None);
    assert!(
        effects
            .packets_sent()
            .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/end")),
        "mid-session startup should send /end instead of applying a combo directly"
    );
    assert!(!h.zinc.state().loading_combo);

    // Once LFS lands in the lobby, LobbyEntered kicks off the ballot load.
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    assert!(h.zinc.state().loading_combo);
}

#[test]
fn lobby_vote_rejects_joins_and_specs_if_session_starts_early() {
    let mut h = Harness::with_bob("BL1");
    let combo = named_combo("BL1".parse().unwrap(), "Blackwood GP");
    h.zinc.state_mut().active_combo = Some(combo.clone());
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let opt_a = named_combo("AS1".parse().unwrap(), "Aston Cadet");
    let opt_b = named_combo("FE1".parse().unwrap(), "Fern Bay Club");
    let _ = h.update(Input::Msg(Msg::BallotLoaded(Ok(vec![opt_a, opt_b]))), None);
    assert!(h.zinc.state().lobby_vote().is_some());

    // Joining the grid during a vote is rejected.
    let rejected = h.join_req(2, Vehicle::Xfg, Some(&combo));
    assert_rejects(&rejected);

    // If players who stayed seated ready up and LFS starts a session anyway,
    // ZINC immediately /specs them and sends /end while keeping the vote alive.
    let _ = h.feed(Npl {
        ucid: ConnectionId(2),
        plid: BOB_PLID,
        nump: 1,
        cname: Vehicle::Xfg,
        ..Default::default()
    });
    let started = h.feed(Rst {
        track: "BL1".parse().unwrap(),
        racelaps: RaceLaps::Laps(3),
        ..Default::default()
    });
    assert!(
        started
            .packets_sent()
            .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/spec bob")),
        "should /spec seated players who started during a vote"
    );
    assert!(
        started
            .packets_sent()
            .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/end")),
        "should /end the session to return to the lobby vote"
    );
    assert!(h.zinc.state().lobby_vote().is_some());
}

fn vote_cancelled(effects: &Effects<Msg>) -> bool {
    effects
        .packets_sent()
        .any(|p| matches!(p, Packet::Tiny(t) if t.subt == TinyType::Vtc))
}

fn send_vote(
    h: &mut Harness,
    action: VtnAction,
    phase: DirectorPhase,
    rounds: Option<(u32, u32)>,
) -> Effects<Msg> {
    let cx = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase,
        config: None,
        rounds,
    });
    h.zinc.update(
        Input::Packet(
            Vtn {
                ucid: BOB_UCID,
                action,
                ..Vtn::default()
            }
            .into(),
        ),
        &cx,
    )
}

#[test]
fn restart_votes_only_allowed_during_non_final_grace() {
    let mut h = Harness::with_bob("BL1");
    let grace = DirectorPhase::Racing {
        grace_until: Some(h.now + Duration::from_secs(30)),
    };
    let racing = DirectorPhase::Racing { grace_until: None };
    let practice = DirectorPhase::Practice {
        ends_at: h.now + Duration::from_secs(20),
    };

    // Allowed during post-race grace on non-final (or uncounted) rounds.
    assert!(!vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        grace,
        Some((0, 2))
    )));
    assert!(!vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        grace,
        None
    )));

    // Blocked on the final round, mid-race, in practice, and while setting up.
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        grace,
        Some((1, 2))
    )));
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        racing,
        Some((0, 2))
    )));
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        practice,
        Some((0, 2))
    )));
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        DirectorPhase::SettingUp,
        Some((0, 2))
    )));

    // Blocked while a combo rotation is loading.
    h.zinc.state_mut().set_loading_combo(true);
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Restart,
        grace,
        Some((0, 2))
    )));
}

#[test]
fn qualify_votes_always_cancelled_and_end_votes_blocked_while_loading() {
    let mut h = Harness::with_bob("BL1");
    let racing = DirectorPhase::Racing { grace_until: None };
    let practice = DirectorPhase::Practice {
        ends_at: h.now + Duration::from_secs(20),
    };

    assert!(
        send_vote(&mut h, VtnAction::None, racing, None)
            .packets_sent()
            .next()
            .is_none()
    );
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::Qualify,
        racing,
        None
    )));

    assert!(!vote_cancelled(&send_vote(
        &mut h,
        VtnAction::End,
        racing,
        None
    )));
    assert!(!vote_cancelled(&send_vote(
        &mut h,
        VtnAction::End,
        practice,
        None
    )));
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::End,
        DirectorPhase::SettingUp,
        None
    )));

    // Host-originated actions (e.g. director /restart or /end) are never cancelled.
    let cx = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: racing,
        config: None,
        rounds: None,
    });
    let host_restart = h.zinc.update(
        Input::Packet(
            Vtn {
                ucid: ConnectionId::LOCAL,
                action: VtnAction::Restart,
                ..Vtn::default()
            }
            .into(),
        ),
        &cx,
    );
    assert!(host_restart.packets_sent().next().is_none());

    h.zinc.state_mut().set_loading_combo(true);
    assert!(vote_cancelled(&send_vote(
        &mut h,
        VtnAction::End,
        racing,
        None
    )));
}

#[test]
fn grace_period_announces_vote_once_per_race() {
    let mut h = Harness::with_bob("BL1");
    let grace = DirectorPhase::Racing {
        grace_until: Some(h.now + Duration::from_secs(30)),
    };
    let finish_bob = |h: &mut Harness, rounds| {
        let _ = h.feed(Fin {
            plid: BOB_PLID,
            ..Default::default()
        });
        let packet: Packet = res(RaceConfirmFlags::empty()).into();
        let events = h.world.apply(&packet).events;
        let cx = Context::new(&h.world, h.now).with_director(DirectorStatus {
            phase: grace,
            config: None,
            rounds,
        });
        let mut effects = h.zinc.update(Input::Packet(packet), &cx);
        for ev in events {
            effects = effects.and(h.zinc.update(Input::World(ev), &cx));
        }
        effects
    };

    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);

    // First finisher announces restart vote on non-final rounds; a repeat does not re-announce.
    let first = finish_bob(&mut h, Some((0, 2)));
    assert!(
        first
            .packets_sent()
            .any(|p| matches!(p, Packet::Mtc(m) if m.text.contains("vote to restart")))
    );
    assert!(
        !finish_bob(&mut h, Some((0, 2)))
            .packets_sent()
            .any(|p| matches!(p, Packet::Mtc(_)))
    );

    // Starting the next round resets the flag and announces vote-to-end on the final round.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let final_round = finish_bob(&mut h, Some((1, 2)));
    assert!(
        final_round
            .packets_sent()
            .any(|p| matches!(p, Packet::Mtc(m) if m.text.contains("vote to end")))
    );
}
