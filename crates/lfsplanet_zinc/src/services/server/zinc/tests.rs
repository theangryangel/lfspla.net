use std::time::{Duration, Instant};

use insim::{
    Packet,
    core::{speed::ClosingSpeed, track::Track, vehicle::Vehicle},
    insim::{
        Axi, Cnl, Con, ConInfo, Fin, Flg, FlgType, JrrAction, Mso, MsoUserType, Ncn, Npl, Pit,
        PlayerType, Pll, RaceConfirmFlags, RaceLaps, Res, Rst, Sta, TyreCompound,
    },
};
use insim_extra::{
    director::{
        DirectorConfig, DirectorEvent, DirectorPhase, DirectorStatus, Handicap, Layout, NextStage,
        RaceEnded, Ready,
    },
    kitcar::{Input, Service},
    world::World,
};
use tokio::sync::mpsc::UnboundedReceiver;

use super::{
    licence::{LadderEntry, test_ladder},
    *,
};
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

    fn set_sr(&mut self, rating: i16) {
        self.zinc.state_mut().driver_mut(BOB_UCID).safety_rating = rating;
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

fn combo_entry(id: &str, mut entry: LadderEntry, class: Option<&str>) -> ZincComboEntry {
    if class.is_some() {
        entry.class = class.map(str::to_owned);
    }
    ZincComboEntry {
        zinc_vehicle_id: id.into(),
        entry,
    }
}

fn combo_meta(id: &str, entries: Vec<ZincComboEntry>) -> ZincComboMeta {
    ZincComboMeta {
        combo_id: id.into(),
        display_name: id.into(),
        author: None,
        safety_mode: SafetyMode::Standard,
        min_safety_rating: None,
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
fn clean_results_award_points_and_unlock_rungs() {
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

    // Climb the rest of the ladder.
    for _ in 0..4 {
        h.start_race("BL1", None);
        h.spawn_bob(Vehicle::Uf1);
        let _ = h.feed(Fin {
            plid: BOB_PLID,
            ..Default::default()
        });
        let _ = h.feed(res(RaceConfirmFlags::empty()));
        h.end_to_practice("BL1");
    }
    assert_eq!(h.driver().points, 5);
    assert!(
        h.driver()
            .can_drive(&test_ladder(), Vehicle::Lx4, Handicap::NONE)
    );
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

    // Racing: raised yellow counts, lowered doesn't; rapid contact bursts merge.
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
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
fn joins_enforce_licence_venue_cars_and_pending_loads() {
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
                combo_entry("uf1", LadderEntry::unrestricted(Vehicle::Uf1), None),
                combo_entry("xrg", LadderEntry::unrestricted(Vehicle::Xrg), None),
                combo_entry("fxo", LadderEntry::unrestricted(Vehicle::Fxo), None),
            ],
        ),
    );

    // Starters allowed; locked cars rejected; AI & unknown connections allowed.
    assert_spawns(&h.join_req(2, Vehicle::Uf1, Some(&bl1)));
    assert_rejects(&h.join_req(2, Vehicle::Xrg, Some(&bl1)));

    let ai = Npl {
        ucid: BOB_UCID,
        nump: 0,
        ptype: PlayerType::AI,
        cname: Vehicle::Fxo,
        ..Default::default()
    };
    assert_spawns(&h.update(Input::Packet(ai.clone().into()), Some(&bl1)));
    assert_spawns(&h.join_req(9, Vehicle::Fxo, Some(&bl1)));

    // Pending join is resolved once the driver's DB load completes.
    let _ = h.zinc.state_mut().drivers.insert(
        BOB_UCID,
        DriverState::Loading {
            pending_join: Some(PendingJoin {
                vehicle: Vehicle::Xrg,
                handicap: Handicap::NONE,
                tyres: Default::default(),
            }),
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
        Some(&bl1),
    );
    assert_spawns(&loaded);
    assert!(h.zinc.state().loaded_driver(BOB_UCID).is_some());

    // Combo car restrictions override licence (and block AI), and mismatched tracks reject joins.
    let bl3 = zinc_combo(
        DirectorConfig::untimed("BL3".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Xrg]),
        combo_meta(
            "bl3",
            vec![
                combo_entry("uf1", LadderEntry::unrestricted(Vehicle::Uf1), None),
                combo_entry("xrg", LadderEntry::unrestricted(Vehicle::Xrg), None),
            ],
        ),
    );
    let _ = h.feed(Sta {
        track: bl3.config.track,
        ..Default::default()
    });
    h.zinc.state_mut().set_connected(BOB_UCID, 5);
    assert_rejects(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3)));
    assert_rejects(&h.update(Input::Packet(ai.into()), Some(&bl3)));
    assert_spawns(&h.join_req(2, Vehicle::Xrg, Some(&bl3)));

    let _ = h.feed(Sta {
        track: "FE1".parse().unwrap(),
        ..Default::default()
    });
    assert_rejects(&h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3)));
}

#[test]
fn handicap_variants_enforce_setup() {
    let fxo3 = LadderEntry {
        handicap: Handicap::new(0, 25),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let fxo = LadderEntry::unrestricted(Vehicle::Fxo);
    let mut h = Harness::new(Ladder::from_entries([(0, fxo3.clone()), (10, fxo.clone())]));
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

    let multi = zinc_combo(
        DirectorConfig::untimed(as1).vehicles([Vehicle::Fxo]),
        combo_meta(
            "aston-cadet",
            vec![
                combo_entry("fxo3", fxo3.clone(), Some("Class B")),
                combo_entry("fxo", fxo, Some("Class A")),
            ],
        ),
    );
    let single = zinc_combo(
        DirectorConfig::untimed(as1).vehicles([Vehicle::Fxo]),
        combo_meta(
            "aston-cadet",
            vec![combo_entry("fxo3", fxo3, Some("Class B"))],
        ),
    );

    // 0-pt driver must run 25% intake on multi-variant combo.
    assert_rejects(&h.join_req(2, Vehicle::Fxo, Some(&multi)));
    let restricted = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        h_tres: 25,
        ..Default::default()
    };
    assert_spawns(&h.update(Input::Packet(restricted.clone().into()), Some(&multi)));

    // Even with 10 pts, a single-variant combo still enforces the 25% intake floor.
    h.zinc.state_mut().set_connected(BOB_UCID, 10);
    assert_spawns(&h.join_req(2, Vehicle::Fxo, Some(&multi)));
    assert_rejects(&h.join_req(2, Vehicle::Fxo, Some(&single)));
    assert_spawns(&h.update(Input::Packet(restricted.into()), Some(&single)));
}

#[test]
fn safety_rating_gates_vehicles_combos_and_variants() {
    let mut h = Harness::with_bob("BL1");
    let gated_xfg = LadderEntry {
        min_safety_rating: Some(300),
        ..LadderEntry::unrestricted(Vehicle::Xfg)
    };
    let gated_fxo3 = LadderEntry {
        handicap: Handicap::new(0, 25),
        min_safety_rating: Some(300),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    h.zinc.state_mut().ladder = Ladder::from_entries([
        (0, LadderEntry::unrestricted(Vehicle::Uf1)),
        (0, LadderEntry::unrestricted(Vehicle::Fxo)),
        (0, gated_fxo3.clone()),
        (2, gated_xfg.clone()),
    ]);
    let xfg_combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Xfg]),
        combo_meta(
            "xfg-sr",
            vec![
                combo_entry("uf1", LadderEntry::unrestricted(Vehicle::Uf1), None),
                combo_entry("xfg", gated_xfg, None),
            ],
        ),
    );

    // Vehicle SR floor gates joins without losing points, and SR alone never bypasses points.
    h.zinc.state_mut().set_connected(BOB_UCID, 2);
    h.set_sr(299);
    assert_rejects(&h.join_req(2, Vehicle::Xfg, Some(&xfg_combo)));
    h.set_sr(300);
    assert_spawns(&h.join_req(2, Vehicle::Xfg, Some(&xfg_combo)));
    h.zinc.state_mut().set_connected(BOB_UCID, 1);
    h.set_sr(499);
    assert_rejects(&h.join_req(2, Vehicle::Xfg, Some(&xfg_combo)));

    // Combo SR floor applies even in Suspended safety mode.
    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        ZincComboMeta {
            safety_mode: SafetyMode::Suspended,
            min_safety_rating: Some(350),
            ..combo_meta(
                "sr-gated",
                vec![combo_entry(
                    "uf1",
                    LadderEntry::unrestricted(Vehicle::Uf1),
                    None,
                )],
            )
        },
    );
    h.set_sr(349);
    assert_rejects(&h.join_req(2, Vehicle::Uf1, Some(&combo)));
    h.set_sr(350);
    assert_spawns(&h.join_req(2, Vehicle::Uf1, Some(&combo)));

    // Active restricted variant's SR floor cannot be bypassed by an unrestricted variant of FXO.
    let variant_combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Fxo]),
        combo_meta("variants", vec![combo_entry("fxo3", gated_fxo3, None)]),
    );
    h.set_sr(299);
    let fxo3_req = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        h_tres: 25,
        ..Default::default()
    };
    assert_rejects(&h.update(Input::Packet(fxo3_req.clone().into()), Some(&variant_combo)));
    h.set_sr(300);
    assert_spawns(&h.update(Input::Packet(fxo3_req.into()), Some(&variant_combo)));
}

#[test]
fn tyre_restrictions_enforced_on_join_pit_and_session_start() {
    use TyreCompound::{Hybrid, NoChange, RoadNormal, RoadSuper};

    let mut h = Harness::with_bob("BL1");
    let mut entry = LadderEntry::unrestricted(Vehicle::Xfg);
    entry.tyres = TyreChoices(vec![RoadNormal, RoadSuper]);
    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Xfg]),
        combo_meta("tyre-test", vec![combo_entry("xfg", entry, None)]),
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
        h.zinc.state().player_setups[&BOB_PLID].tyres,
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
            vec![combo_entry(
                "fxo3",
                LadderEntry {
                    handicap: Handicap::new(0, 25),
                    ..LadderEntry::unrestricted(Vehicle::Fxo)
                },
                None,
            )],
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
    assert_eq!(race.entries[0].zinc_vehicle_id.as_deref(), Some("fxo3"));
    assert_eq!(race.entries[0].points, 1);

    let _ = h.feed(Pll {
        plid: BOB_PLID,
        ..Default::default()
    });
    assert!(!h.zinc.state().player_setups.contains_key(&BOB_PLID));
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
fn combo_entry_access_rejects_unconfigured_ladder_variants() {
    let uf1 = LadderEntry::unrestricted(Vehicle::Uf1);
    let fxo3 = LadderEntry {
        handicap: Handicap::new(0, 31),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let ronys_fxo = LadderEntry {
        handicap: Handicap::new(0, 5),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let fxo = LadderEntry::unrestricted(Vehicle::Fxo);
    let mut h = Harness::new(Ladder::from_entries([
        (0, uf1.clone()),
        (50, fxo3),
        (100, ronys_fxo.clone()),
        (120, fxo.clone()),
    ]));
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });
    // Driver owns uf1 and fxo3 (60 pts), but NOT ronys-fxo (100) or fxo (120).
    h.zinc.state_mut().set_connected(BOB_UCID, 60);

    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Fxo]),
        combo_meta(
            "scawens-rt",
            vec![
                combo_entry("uf1", uf1, None),
                combo_entry("ronys-fxo", ronys_fxo, None),
                combo_entry("fxo", fxo, None),
            ],
        ),
    );

    assert_rejects(&h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo)));
    // Trying to sneak fxo3 (31% intake) onto a combo that doesn't include it is also rejected.
    let restricted_join = h.update(
        Input::Packet(
            Npl {
                ucid: BOB_UCID,
                nump: 0,
                cname: Vehicle::Fxo,
                h_tres: 31,
                ..Default::default()
            }
            .into(),
        ),
        Some(&combo),
    );
    assert_rejects(&restricted_join);
}

#[test]
fn combo_entry_access_allows_extra_restriction_for_unlocked_variant() {
    let uf1b = LadderEntry {
        handicap: Handicap::new(0, 20),
        ..LadderEntry::unrestricted(Vehicle::Uf1)
    };
    let uf1 = LadderEntry::unrestricted(Vehicle::Uf1);
    let mut h = Harness::new(Ladder::from_entries([(0, uf1b.clone()), (3, uf1.clone())]));
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        ..Default::default()
    });

    let mixed = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta(
            "kyoto-mini-oval",
            vec![
                combo_entry("uf1b", uf1b, None),
                combo_entry("uf1", uf1, None),
            ],
        ),
    );
    let extra_restricted = h.update(
        Input::Packet(
            Npl {
                ucid: BOB_UCID,
                nump: 0,
                cname: Vehicle::Uf1,
                h_tres: 25,
                ..Default::default()
            }
            .into(),
        ),
        Some(&mixed),
    );
    assert_spawns(&extra_restricted);
    assert_rejects(&h.join_req(BOB_UCID.0, Vehicle::Uf1, Some(&mixed)));
}

#[test]
fn loaner_grants_lowest_requirement_vehicles_when_driver_has_none() {
    let mut h = Harness::with_bob("KY1");
    let fxo = LadderEntry::unrestricted(Vehicle::Fxo);
    let rb4 = LadderEntry::unrestricted(Vehicle::Rb4);
    let xrt = LadderEntry::unrestricted(Vehicle::Xrt);
    h.zinc.state_mut().ladder = Ladder::from_entries([
        (0, LadderEntry::unrestricted(Vehicle::Uf1)),
        (120, fxo.clone()),
        (120, rb4.clone()),
        (160, xrt.clone()),
    ]);
    let combo = zinc_combo(
        DirectorConfig::untimed("KY1".parse().unwrap()).vehicles([
            Vehicle::Fxo,
            Vehicle::Rb4,
            Vehicle::Xrt,
        ]),
        combo_meta(
            "tbo-only",
            vec![
                combo_entry("fxo", fxo, Some("TBO")),
                combo_entry("rb4", rb4, Some("TBO")),
                combo_entry("xrt", xrt, Some("TBO")),
            ],
        ),
    );

    // At 0 pts, Bob has no qualifying vehicles at this venue: tied lowest (FXO, RB4) are loaners.
    assert_spawns(&h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo)));
    assert_spawns(&h.join_req(BOB_UCID.0, Vehicle::Rb4, Some(&combo)));
    assert_rejects(&h.join_req(BOB_UCID.0, Vehicle::Xrt, Some(&combo)));

    // Once Bob unlocks FXO/RB4 (120 pts), joins still succeed normally.
    h.zinc.state_mut().set_connected(BOB_UCID, 120);
    assert_spawns(&h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo)));
}

#[test]
fn join_request_rejected_while_director_is_setting_up() {
    let mut h = Harness::with_bob("KY1X");
    let combo = zinc_combo(
        DirectorConfig::untimed("KY1X".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta(
            "ky1x",
            vec![combo_entry(
                "uf1",
                LadderEntry::unrestricted(Vehicle::Uf1),
                None,
            )],
        ),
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
            vec![combo_entry(
                "uf1",
                LadderEntry {
                    tyres: TyreChoices(vec![TyreCompound::RoadNormal]),
                    ..LadderEntry::unrestricted(Vehicle::Uf1)
                },
                None,
            )],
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
    assert!(h.zinc.state().player_setups.contains_key(&BOB_PLID));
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

    // RotateLoaded(Ok) applies the new combo and ladder; manual errors don't retry, automatic errors do.
    let cx = make_cx(&h.world, h.now, None);
    let updated_ladder = Ladder::from_entries([(0, LadderEntry::unrestricted(Vehicle::Lx4))]);
    let ok = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: None,
            result: Ok((next, updated_ladder)),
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
    assert!(
        h.zinc
            .state()
            .ladder()
            .entries_for(Vehicle::Lx4)
            .any(|(points, _)| points == 0)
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
