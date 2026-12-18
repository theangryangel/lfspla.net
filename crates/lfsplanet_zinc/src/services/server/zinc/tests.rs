use std::time::{Duration, Instant};

use insim::{
    Packet,
    core::{speed::ClosingSpeed, track::Track, vehicle::Vehicle},
    insim::{
        Axi, Btc, Cnl, Con, ConInfo, Fin, Flg, FlgType, JrrAction, Mso, MsoUserType, Ncn, Npl, Pit,
        PlayerType, Pll, RaceConfirmFlags, RaceLaps, Res, Rst, Slc, SoundType, Sta, TyreCompound,
    },
};
use insim_extra::{
    director::{DirectorConfig, DirectorPhase, DirectorStatus, Handicap, Layout, NextStage},
    kitcar::{Input, Service},
    world::World,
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
        let _ = self.end_to_practice_effects(track);
    }

    fn end_to_practice_effects(&mut self, track: &str) -> Effects<Msg> {
        self.feed(Rst {
            track: track.parse().unwrap(),
            racelaps: RaceLaps::Practice,
            ..Default::default()
        })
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

fn chat(effects: &Effects<Msg>) -> Vec<String> {
    effects
        .packets_sent()
        .filter_map(|p| match p {
            Packet::Mtc(mtc) => Some(mtc.text.clone()),
            _ => None,
        })
        .collect()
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

fn fxo_variants() -> (Harness, ZincCombo, ZincCombo) {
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
    (h, multi, single)
}

fn tyre_combo() -> ZincCombo {
    let mut entry = LadderEntry::unrestricted(Vehicle::Xfg);
    entry.tyres = TyreChoices(vec![TyreCompound::RoadNormal, TyreCompound::RoadSuper]);
    zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Xfg]),
        combo_meta("tyre-test", vec![combo_entry("xfg", entry, None)]),
    )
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
    let first = h.end_to_practice_effects("BL1");
    assert_eq!(h.driver().points, 1);
    assert!(
        chat(&first)
            .iter()
            .any(|msg| msg == "^2+1 point^7 - you have ^21")
    );
    assert!(first.packets_sent().any(|p| matches!(
        p,
        Packet::Mtc(mtc)
            if mtc.ucid == ConnectionId::ALL
                && mtc.sound == SoundType::Silent
                && mtc.text.contains("can now drive ^31DFF72")
    )));

    // Climb the rest of the ladder, then verify points past the top don't broadcast an unlock.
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
    assert!(
        h.driver()
            .can_drive(&test_ladder(), Vehicle::Lx4, Handicap::NONE)
    );

    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    let top = h.end_to_practice_effects("BL1");
    assert_eq!(h.driver().points, 6);
    assert!(chat(&top).iter().all(|c| !c.contains("Licence up")));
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
    let e1 = h.update(Input::Packet(heavy_contact().into()), None);
    h.now += Duration::from_millis(500);
    let e2 = h.update(Input::Packet(heavy_contact().into()), None);
    assert_eq!((h.driver().yellows, h.driver().collisions), (1, 1));
    assert!(chat(&e1).iter().any(|m| m.contains("+4x")));
    assert_eq!(chat(&e2), Vec::<String>::new());

    // Push past the 17x incident cap -> warning, limit reached, finish points forfeited.
    let (mut saw_warning, mut saw_cap) = (false, false);
    for _ in 0..4 {
        h.now += Duration::from_secs(4);
        let msgs = chat(&h.update(Input::Packet(heavy_contact().into()), None));
        saw_warning |= msgs.iter().any(|m| m.contains("Incident warning"));
        saw_cap |= msgs.iter().any(|m| m.contains("Incident limit reached"));
    }
    assert!(saw_warning && saw_cap);

    let res_effects = h.update(Input::Packet(res(RaceConfirmFlags::empty()).into()), None);
    assert_eq!(h.driver().points, 0);
    assert!(
        chat(&res_effects)
            .iter()
            .any(|m| m.contains("No points awarded"))
    );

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
    let xrg = h.join_req(2, Vehicle::Xrg, Some(&bl1));
    assert_rejects(&xrg);
    assert!(chat(&xrg)[0].contains("haven't unlocked the XRG"));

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

    // Combo car restrictions override licence (and block AI), and mismatched tracks wait for setup.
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
    let stale = h.join_req(2, Vehicle::Mod(0x1D_FF72), Some(&bl3));
    assert_rejects(&stale);
    assert_eq!(chat(&stale), ["^3Setting up, please wait..."]);
}

#[test]
fn handicap_variants_enforce_setup_and_garage_hints() {
    let (mut h, multi, single) = fxo_variants();

    // 0-pt driver must run 25% intake on multi-variant combo.
    let rejected = h.join_req(2, Vehicle::Fxo, Some(&multi));
    assert_rejects(&rejected);
    assert!(chat(&rejected).iter().any(|m| m.contains("25% intake")));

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

    // Garage bar lists active venue variants and fits within 127 bytes for long mod names,
    // without spamming chat on Slc.
    let _ = h.feed_with(
        insim::insim::Cim {
            ucid: BOB_UCID,
            mode: insim::insim::CimMode::Garage(insim::insim::CimSubModeGarage::Info),
            ..Default::default()
        },
        Some(&multi),
    );
    let select = Slc {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        ..Default::default()
    };
    assert_eq!(
        chat(&h.feed_with(select, Some(&multi))),
        Vec::<String>::new()
    );
    h.zinc.state_mut().active_combo = Some(multi.clone());
    let multi_bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&multi)))
        .unwrap();
    assert_eq!(multi_bar.variant_count, 2);
    h.zinc.state_mut().active_combo = Some(single.clone());
    let single_bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&single)))
        .unwrap();
    assert_eq!(single_bar.variant_count, 1);
    assert_eq!(
        single_bar.text,
        "^3FXO - FXO Turbo^7: 25% intake ^8| ^2Available"
    );

    let mod_car = Vehicle::Mod(0x1D_FF72);
    let long_combo = zinc_combo(
        DirectorConfig::untimed("AS1".parse().unwrap()),
        combo_meta(
            "named-mod",
            vec![combo_entry(
                "example",
                LadderEntry {
                    name: Some("é".repeat(100)),
                    handicap: Handicap::new(50, 25),
                    ..LadderEntry::unrestricted(mod_car)
                },
                None,
            )],
        ),
    );
    assert_eq!(
        chat(&h.feed_with(
            Slc {
                ucid: BOB_UCID,
                cname: mod_car,
                ..Default::default()
            },
            Some(&long_combo),
        )),
        Vec::<String>::new()
    );
    let bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&long_combo)))
        .unwrap();
    assert!(bar.text.len() <= 127);
    assert!(bar.text.contains("1DFF72") && bar.text.contains("50kg, 25% intake"));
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
    let combo = tyre_combo();

    // Mixing permitted compounds is legal; any disallowed wheel rejects join.
    let mut req = Npl {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        tyres: [RoadNormal, RoadSuper, RoadNormal, RoadSuper],
        ..Default::default()
    };
    assert_spawns(&h.feed_with(req.clone(), Some(&combo)));
    req.tyres[3] = Hybrid;
    assert_rejects(&h.feed_with(req.clone(), Some(&combo)));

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
    use crate::models::entry::EntryStatus;

    for penalty in [
        RaceConfirmFlags::DID_NOT_PIT,
        RaceConfirmFlags::PENALTY_DT,
        RaceConfirmFlags::PENALTY_SG,
    ] {
        for departed in [false, true] {
            let mut h = Harness::with_bob("BL1");
            h.start_race("BL1", None);
            h.spawn_bob(Vehicle::Uf1);
            // The FIN has no penalty yet. RES disqualifies Bob, even though
            // its result number still says P1. Alice subsequently wins P1.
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
            assert_eq!(
                record
                    .entries
                    .iter()
                    .filter(|e| e.finish_position == Some(1))
                    .count(),
                1
            );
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
#[allow(
    clippy::too_many_lines,
    reason = "exercise prompt appearance, countdowns and removal on one live screen"
)]
fn lower_left_prompts_only_render_when_needed() {
    use insim::insim::{BtnStyleFlags, Psf, RaceFlags};
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let track = "BL1".parse().unwrap();
    let combo = named_combo(track, "Blackwood GP");
    h.zinc.state_mut().active_combo = Some(combo.clone());
    let director = DirectorStatus {
        phase: DirectorPhase::Ready {
            next: NextStage::Race,
        },
        config: Some(&combo.config),
        rounds: Some((0, 3)),
    };
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let mut draw = |h: &Harness, elapsed, director| {
        let now = h.now + Duration::from_secs(elapsed);
        let cx = Context::new(&h.world, now).with_director(director);
        let packets = screen.render(&mut pool, now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &cx)
        });
        (packets, screen.redraw_at())
    };
    let (packets, deadline) = draw(&h, 0, director);
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.t > 0)),
        "no permanent lower-left lobby prompt: {packets:?}"
    );
    assert_eq!(deadline, Some(h.now + Duration::from_secs(10)));

    let _ = h.feed(Rst {
        track,
        racelaps: RaceLaps::Laps(3),
        flags: RaceFlags::MUST_PIT,
        ..Default::default()
    });
    h.spawn_bob(Vehicle::Xfg);
    let (packets, deadline) = draw(&h, 6, director);
    let buttons: Vec<_> = packets
        .iter()
        .filter_map(|p| match p {
            Packet::Btn(btn) if btn.t > 0 => Some(btn),
            _ => None,
        })
        .collect();
    let [background, pit] = buttons.as_slice() else {
        panic!("{packets:?}");
    };
    assert!(background.bstyle.flags.contains(BtnStyleFlags::LIGHT));
    assert!(!background.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert_eq!(
        (background.l, background.t, background.w, background.h),
        (40, 138, 50, 7)
    );
    assert_eq!(pit.text, "Must pit");
    assert_eq!(
        pit.bstyle.colour,
        insim::insim::BtnStyleColour::SelectedText
    );
    assert_eq!((pit.l, pit.t, pit.w, pit.h), (41, 139, 48, 5));
    assert!(!pit.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(10)));
    let (packets, deadline) = draw(&h, 11, director);
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.t > 0))
    );
    assert_eq!(deadline, Some(h.now + Duration::from_secs(20)));

    let long_restart = DirectorStatus {
        phase: DirectorPhase::Racing {
            grace_until: Some(h.now + Duration::from_secs(137)),
        },
        ..director
    };
    let (packets, _) = draw(&h, 17, long_restart);
    assert!(packets.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "Restart in up to 120s" && b.t == 139 && b.l == 41)));

    let restart = DirectorStatus {
        phase: DirectorPhase::Racing {
            grace_until: Some(h.now + Duration::from_secs(26)),
        },
        ..director
    };
    let (packets, deadline) = draw(&h, 17, restart);
    assert!(packets.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "^1Restart in up to 9s!" && b.t == 139 && b.l == 41)));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(18)));
    let (packets, _) = draw(&h, 21, restart);
    assert!(packets.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "^1Restart in up to 5s!")));

    let _ = h.feed(Pit {
        plid: BOB_PLID,
        numstops: 1,
        ..Default::default()
    });
    let _ = h.feed(Psf {
        plid: BOB_PLID,
        ..Default::default()
    });
    let (packets, _) = draw(&h, 22, director);
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.t > 0))
    );
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, Packet::Bfn(b) if b.clickid == pit.clickid))
    );

    let rotation = DirectorStatus {
        rounds: Some((2, 3)),
        ..restart
    };
    let (packets, deadline) = draw(&h, 23, rotation);
    let texts: Vec<_> = packets
        .iter()
        .filter_map(|p| match p {
            Packet::Btn(b) if b.t > 0 => {
                assert!(b.l >= 40 && b.l + b.w <= 90 && b.t + b.h <= 145, "{b:?}");
                Some(b.text.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"^1Track changes in up to 3s!"));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(24)));

    let loading = DirectorStatus {
        phase: DirectorPhase::SettingUp,
        ..director
    };
    let (packets, deadline) = draw(&h, 26, loading);
    assert!(packets.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "^3Loading the next track")));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(30)));
    let (packets, deadline) = draw(&h, 27, director);
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.t > 0))
    );
    assert!(packets.iter().any(|p| matches!(p, Packet::Bfn(_))));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(30)));
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercise the full browser journey and venue changes on one live screen"
)]
fn cars_panel_browses_classes_paginates_and_handles_venue_changes() {
    use crate::services::server::ui::cars::CarsContent;
    use insim::{
        identifiers::ClickId,
        insim::{Btn, BtnStyleFlags},
    };
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};
    use std::collections::HashMap;

    fn draw(
        h: &mut Harness,
        screen: &mut Screen<Msg>,
        pool: &mut ClickIdPool,
        combo: Option<&ZincCombo>,
        buttons: &mut HashMap<ClickId, Btn>,
    ) {
        h.zinc.state_mut().active_combo = combo.cloned();
        for packet in screen.render(pool, h.now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, combo))
        }) {
            match packet {
                Packet::Btn(btn) => {
                    assert!(u16::from(btn.t) + u16::from(btn.h) <= 200, "{btn:?}");
                    assert!(u16::from(btn.l) + u16::from(btn.w) <= 200, "{btn:?}");
                    buttons.insert(btn.clickid, btn);
                }
                Packet::Bfn(bfn) => {
                    buttons.remove(&bfn.clickid);
                }
                _ => {}
            }
        }
    }

    fn click(
        h: &mut Harness,
        screen: &mut Screen<Msg>,
        pool: &mut ClickIdPool,
        buttons: &HashMap<ClickId, Btn>,
        label: &str,
        combo: Option<&ZincCombo>,
    ) {
        let clickid = buttons
            .values()
            .filter(|btn| btn.text == label && btn.bstyle.flags.contains(BtnStyleFlags::CLICK))
            .min_by_key(|btn| btn.t)
            .unwrap_or_else(|| panic!("missing clickable {label}"))
            .clickid;
        for msg in screen.handle(
            &Btc {
                ucid: BOB_UCID,
                clickid,
                ..Default::default()
            }
            .into(),
            pool,
        ) {
            let _ = h.update(Input::Msg(msg), combo);
        }
    }

    let mut h = Harness::with_bob("BL1");
    let ladder_entries: Vec<_> = (0..8)
        .flat_map(|class| {
            (0..5).map(move |row| {
                let vehicle = Vehicle::Mod(0x10_0000 + class * 16 + row);
                (
                    if row == 0 { 0 } else { 10 },
                    LadderEntry {
                        class: Some(format!("Class {class}")),
                        ..LadderEntry::unrestricted(vehicle)
                    },
                )
            })
        })
        .collect();
    let full_venue = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()),
        combo_meta(
            "full",
            ladder_entries
                .iter()
                .enumerate()
                .map(|(i, (_, entry))| ZincComboEntry {
                    zinc_vehicle_id: format!("v{i}"),
                    entry: entry.clone(),
                })
                .collect(),
        ),
    );
    h.zinc.state_mut().ladder = Ladder::from_entries(ladder_entries);
    h.zinc.state_mut().active_combo = Some(full_venue.clone());
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let mut buttons = HashMap::new();
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    assert!(
        buttons
            .values()
            .any(|btn| btn.text == "Class 0 - 1 of 5 available | 0 other drivers >")
    );
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        ">",
        Some(&full_venue),
    );
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        "Class 6 - 1 of 5 available | 0 other drivers >",
        Some(&full_venue),
    );
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    let selected = h
        .zinc
        .state()
        .cars_page(BOB_UCID, &make_cx(&h.world, h.now, Some(&full_venue)))
        .unwrap();
    assert_eq!((selected.page, selected.pages), (0, 2));
    let CarsContent::Vehicles { class, rows } = selected.content else {
        panic!("expected class table")
    };
    assert_eq!(class, "Class 6");
    assert!(rows[0].available);
    assert!(rows[1..].iter().all(|row| !row.available));
    for label in ["Minimum setup", "Tyres", "Requirements", "Access"] {
        assert!(buttons.values().any(|btn| btn.text == label));
    }
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        ">",
        Some(&full_venue),
    );
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    assert_eq!(h.zinc.state().cars_navigation(BOB_UCID).unwrap().page, 1);
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        "<",
        Some(&full_venue),
    );
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    assert_eq!(
        h.zinc.state().cars_navigation(BOB_UCID).unwrap().page,
        1,
        "Back restores the overview page"
    );
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        "Class 6 - 1 of 5 available | 0 other drivers >",
        Some(&full_venue),
    );
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&full_venue),
        &mut buttons,
    );
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        ">",
        Some(&full_venue),
    );

    // A venue with the same class but fewer vehicles clamps the vehicle page.
    let entry = h
        .zinc
        .state()
        .ladder
        .entries()
        .find(|(_, entry)| entry.class.as_deref() == Some("Class 6"))
        .unwrap()
        .1
        .clone();
    let venue = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()),
        ZincComboMeta {
            min_safety_rating: Some(400),
            ..combo_meta("smaller", vec![combo_entry("one", entry, Some("Class 6"))])
        },
    );
    h.zinc.state_mut().active_combo = Some(venue.clone());
    let selected = h
        .zinc
        .state()
        .cars_page(BOB_UCID, &make_cx(&h.world, h.now, Some(&venue)))
        .unwrap();
    assert_eq!((selected.page, selected.pages), (0, 1));
    let CarsContent::Vehicles { rows, .. } = selected.content else {
        panic!("expected class table")
    };
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].available, "venue safety requirement applies");
    assert!(rows[0].requirements.contains("SR 4.00"));

    // A venue without the selected class returns to its own class overview (showing tyre rules).
    let other_venue = tyre_combo();
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&other_venue),
        &mut buttons,
    );
    let overview = h
        .zinc
        .state()
        .cars_page(BOB_UCID, &make_cx(&h.world, h.now, Some(&other_venue)))
        .unwrap();
    assert_eq!((overview.page, overview.pages), (0, 1));
    let CarsContent::Classes(classes) = overview.content else {
        panic!("expected classes")
    };
    assert_eq!(classes.len(), 1);
    assert_eq!(classes[0].total, 1);
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        &format!(
            "{} - {} of 1 available | 0 other drivers >",
            classes[0].name, classes[0].available
        ),
        Some(&other_venue),
    );
    let tyre_page = h
        .zinc
        .state()
        .cars_page(BOB_UCID, &make_cx(&h.world, h.now, Some(&other_venue)))
        .unwrap();
    let CarsContent::Vehicles { rows, .. } = tyre_page.content else {
        panic!("expected vehicles")
    };
    assert!(rows[0].tyres.contains("Road"));
    draw(
        &mut h,
        &mut screen,
        &mut pool,
        Some(&other_venue),
        &mut buttons,
    );
    click(
        &mut h,
        &mut screen,
        &mut pool,
        &buttons,
        "Close",
        Some(&other_venue),
    );
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());

    let _ = h.chat_cmd(BOB_UCID, "!track");
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Cars(_))
    ));
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
}

#[test]
fn long_welcome_fits_on_screen_and_pages_with_real_clicks() {
    use insim::insim::BtnStyleFlags;
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().motd = Some(Motd::new(&crate::settings::MotdSettings {
        title: "Welcome".into(),
        lines: (0..25).map(|i| format!("Welcome line {i}")).collect(),
        button: Some("LET'S RACE".into()),
    }));
    let _ = h.chat_cmd(BOB_UCID, "?MOTD");
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Welcome(0))
    ));
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let draw = |h: &Harness, screen: &mut Screen<Msg>, pool: &mut ClickIdPool| {
        screen.render(pool, h.now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
        })
    };
    let packets = draw(&h, &mut screen, &mut pool);
    let buttons = packets
        .iter()
        .filter_map(|packet| match packet {
            Packet::Btn(btn) => Some(btn),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        buttons
            .iter()
            .all(|btn| u16::from(btn.t) + u16::from(btn.h) <= 200
                && u16::from(btn.l) + u16::from(btn.w) <= 200)
    );
    let close = buttons.iter().find(|btn| btn.text == "LET'S RACE").unwrap();
    assert!(
        close
            .bstyle
            .flags
            .contains(BtnStyleFlags::CLICK | BtnStyleFlags::DARK)
    );
    assert_eq!(close.bstyle.colour, insim::insim::BtnStyleColour::Ok);
    let next = buttons.iter().find(|btn| btn.text == ">").unwrap();
    let click = |h: &mut Harness, screen: &mut Screen<Msg>, pool: &mut ClickIdPool, clickid| {
        for msg in screen.handle(
            &Btc {
                ucid: BOB_UCID,
                clickid,
                ..Default::default()
            }
            .into(),
            pool,
        ) {
            let _ = h.update(Input::Msg(msg), None);
        }
    };
    click(&mut h, &mut screen, &mut pool, next.clickid);
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Welcome(1))
    ));
    let packets = draw(&h, &mut screen, &mut pool);
    assert!(
        packets
            .iter()
            .any(|packet| matches!(packet, Packet::Btn(btn) if btn.text == "Welcome line 24"))
    );
    let close_id = packets
        .iter()
        .find_map(|packet| match packet {
            Packet::Btn(btn) if btn.text == "LET'S RACE" => Some(btn.clickid),
            _ => None,
        })
        .unwrap_or(close.clickid);
    click(&mut h, &mut screen, &mut pool, close_id);
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
}

#[test]
fn dialog_commands_replace_the_players_slot() {
    use insim::insim::Iii;

    let mut h = Harness::new(test_ladder());
    h.zinc.state_mut().motd = Some(Motd::new(&crate::settings::MotdSettings {
        title: "Welcome".into(),
        lines: vec!["Race clean.".into()],
        button: None,
    }));
    let alice = ConnectionId(3);
    for (ucid, uname) in [
        (ConnectionId::LOCAL, ""),
        (BOB_UCID, "bob"),
        (alice, "alice"),
    ] {
        let _ = h.feed(Ncn {
            ucid,
            uname: uname.into(),
            ..Default::default()
        });
    }
    assert!(h.zinc.state().dialog(ConnectionId::LOCAL).is_none());
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Welcome(0))
    ));
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Cars(_))
    ));
    let _ = h.chat_cmd(BOB_UCID, "!rank");
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Rank(RankView::Loading))
    ));
    let _ = h.chat_cmd(BOB_UCID, "!top");
    let _ = h.update(Input::Msg(Msg::Close(Panel::Rank, BOB_UCID)), None);
    let _ = h.update(
        Input::Msg(Msg::RankLoaded {
            ucid: BOB_UCID,
            result: Err("stale".into()),
        }),
        None,
    );
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Top(TopView::Loading { page: 0 }))
    ));
    let _ = h.feed(Iii {
        ucid: BOB_UCID,
        msg: "motd".into(),
        ..Default::default()
    });
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Welcome(0))
    ));
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
    assert!(matches!(
        h.zinc.state().dialog(alice),
        Some(OpenDialog::Welcome(0))
    ));
}

#[test]
fn lobby_topbar_button_toggles_cars_guide_and_hides_in_session() {
    use insim::insim::BtnStyleFlags;
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let combo = tyre_combo();
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let cx = make_cx(&h.world, h.now, Some(&combo));

    // While the track is still loading (DirectorPhase::SettingUp), the lobby
    // topbar omits the Show available vehicles button.
    h.zinc.state_mut().active_combo = Some(combo.clone());
    let loading_cx = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::SettingUp,
        config: Some(&combo.config),
        rounds: None,
    });
    let loading_packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &loading_cx)
    });
    assert!(
        !loading_packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.text == "^3Show available vehicles")),
        "button must stay hidden while track is loading"
    );

    // Once ready, lobby does not auto-open !cars, and renders a clickable Available vehicles button.
    let packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &cx)
    });
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
    let cars_btn = packets
        .iter()
        .find_map(|p| match p {
            Packet::Btn(b)
                if b.text == "^3Show available vehicles"
                    && b.bstyle.flags.contains(BtnStyleFlags::CLICK) =>
            {
                Some(b.clickid)
            }
            _ => None,
        })
        .expect("lobby topbar includes clickable Available vehicles button");

    // Clicking the button opens !cars.
    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: cars_btn,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        let _ = h.update(Input::Msg(msg), Some(&combo));
    }
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Cars(_))
    ));

    // Clicking again closes !cars.
    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: cars_btn,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        let _ = h.update(Input::Msg(msg), Some(&combo));
    }
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());

    // Once a session starts, the lobby button is removed while !track still works.
    h.start_race("BL1", Some(&combo));
    let cx = make_cx(&h.world, h.now, Some(&combo));
    let packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &cx)
    });
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, Packet::Bfn(bfn) if bfn.clickid == cars_btn))
    );
    let _ = h.chat_cmd(BOB_UCID, "!track");
    assert!(
        h.zinc
            .state()
            .cars_page(BOB_UCID, &make_cx(&h.world, h.now, Some(&combo)))
            .is_some()
    );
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
    let finished = h.end_to_practice_effects("BL1");
    let finished_chat = chat(&finished);
    assert!(
        finished_chat
            .iter()
            .any(|msg| msg == "^2+8 points^7 (+2 finish, +6 P1) - you have ^28"),
        "{finished_chat:?}"
    );
    assert!(
        finished_chat
            .iter()
            .any(|msg| msg == "^2+6 points^7 (+2 finish, +4 P2) - you have ^26"),
        "{finished_chat:?}"
    );
    assert!(
        finished_chat
            .iter()
            .any(|msg| msg == "^2+4 points^7 (+2 finish, +2 P3) - you have ^24"),
        "{finished_chat:?}"
    );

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
    let uf1 = LadderEntry {
        class: Some("Entry".into()),
        ..LadderEntry::unrestricted(Vehicle::Uf1)
    };
    let fxo3 = LadderEntry {
        class: Some("TB3".into()),
        handicap: Handicap::new(0, 31),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let ronys_fxo = LadderEntry {
        class: Some("Ronys".into()),
        handicap: Handicap::new(0, 5),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let fxo = LadderEntry {
        class: Some("TBO".into()),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let ladder = Ladder::from_entries([
        (0, uf1.clone()),
        (50, fxo3),
        (100, ronys_fxo.clone()),
        (120, fxo.clone()),
    ]);
    let mut h = Harness::new(ladder);
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        pname: "Bob".into(),
        ..Default::default()
    });
    // Driver owns uf1 and fxo3 (60 pts), but NOT ronys-fxo (100) or fxo (120).
    h.zinc.state_mut().set_connected(BOB_UCID, 60);

    let combo = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1, Vehicle::Fxo]),
        ZincComboMeta {
            combo_id: "scawens-rt".into(),
            display_name: "BL1".into(),
            author: None,
            safety_mode: SafetyMode::Standard,
            min_safety_rating: None,
            entries: vec![
                ZincComboEntry {
                    zinc_vehicle_id: "uf1".into(),
                    entry: uf1,
                },
                ZincComboEntry {
                    zinc_vehicle_id: "ronys-fxo".into(),
                    entry: ronys_fxo,
                },
                ZincComboEntry {
                    zinc_vehicle_id: "fxo".into(),
                    entry: fxo,
                },
            ],
        },
    );
    h.zinc.state_mut().active_combo = Some(combo.clone());

    let _ = h.feed(insim::insim::Cim {
        ucid: BOB_UCID,
        mode: insim::insim::CimMode::Garage(insim::insim::CimSubModeGarage::Info),
        ..Default::default()
    });
    let _ = h.feed(Slc {
        ucid: BOB_UCID,
        cname: Vehicle::Fxo,
        ..Default::default()
    });
    let bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&combo)))
        .expect("garage bar");
    assert!(bar.text.contains("Locked"), "{}", bar.text);
    assert!(!bar.text.contains("31%"), "{}", bar.text);

    // Joining with unrestricted FXO must NOT suggest fxo3's 31% intake.
    let unrestricted_join = h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo));
    assert!(matches!(
        answer(&unrestricted_join),
        Some(JrrAction::Reject)
    ));
    let msg = chat(&unrestricted_join).join("\n");
    assert!(msg.contains("haven't unlocked"), "{msg}");
    assert!(!msg.contains("31%"), "{msg}");

    // Trying to sneak fxo3 (31% intake) onto this combo is also rejected.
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
    assert!(matches!(answer(&restricted_join), Some(JrrAction::Reject)));
}

#[test]
fn combo_entry_access_allows_extra_restriction_for_unlocked_variant() {
    let uf1b = LadderEntry {
        class: Some("Beginner".into()),
        handicap: Handicap::new(0, 20),
        ..LadderEntry::unrestricted(Vehicle::Uf1)
    };
    let uf1 = LadderEntry {
        class: Some("Entry".into()),
        ..LadderEntry::unrestricted(Vehicle::Uf1)
    };
    let mut h = Harness::new(Ladder::from_entries([(0, uf1b.clone()), (3, uf1.clone())]));
    let _ = h.feed(Sta {
        track: "BL1".parse().unwrap(),
        ..Default::default()
    });
    let _ = h.feed(Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        pname: "Bob".into(),
        ..Default::default()
    });

    let mixed = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        ZincComboMeta {
            combo_id: "kyoto-mini-oval".into(),
            display_name: "BL1".into(),
            author: None,
            safety_mode: SafetyMode::Standard,
            min_safety_rating: None,
            entries: vec![
                ZincComboEntry {
                    zinc_vehicle_id: "uf1b".into(),
                    entry: uf1b,
                },
                ZincComboEntry {
                    zinc_vehicle_id: "uf1".into(),
                    entry: uf1,
                },
            ],
        },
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
    assert!(matches!(answer(&extra_restricted), Some(JrrAction::Spawn)));

    let unrestricted_uf1 = h.join_req(BOB_UCID.0, Vehicle::Uf1, Some(&mixed));
    assert!(matches!(answer(&unrestricted_uf1), Some(JrrAction::Reject)));
    assert!(
        chat(&unrestricted_uf1)
            .iter()
            .any(|line| line.contains("at least 20% intake"))
    );
}

#[test]
fn rotate_command_handles_next_and_specific_combo() {
    let mut h = Harness::with_bob("BL1");

    // Non-admin cannot rotate.
    assert!(
        chat(&h.chat_cmd(BOB_UCID, "!rotate"))
            .iter()
            .all(|msg| !msg.contains("Moving on"))
    );
    assert!(
        chat(&h.chat_cmd(BOB_UCID, "!rotate kyoto-bananini"))
            .iter()
            .all(|msg| !msg.contains("not connected"))
    );

    // Without a DB-backed rotation, both !rotate and !rotate <id> report an error.
    let effects = h.chat_cmd(ConnectionId(0), "!rotate");
    assert!(chat(&effects)[0].contains("not connected to a database"));
    let effects = h.chat_cmd(ConnectionId(0), "!rotate kyoto-bananini");
    assert!(chat(&effects)[0].contains("not connected to a database"));

    // Once loaded, RotateLoaded(Ok) applies the combo to the director;
    // Err reports the failure (and schedules a retry when automatic).
    let cx = make_cx(&h.world, h.now, None);
    let mut named_target = named_combo("KY1".parse().unwrap(), "Kyoto Bananini");
    named_target.meta.combo_id = "kyoto-bananini".into();
    let ok = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: Some(ConnectionId(0)),
            result: Ok(named_target),
        }),
        &cx,
    );
    assert!(chat(&ok)[0].contains("Moving on to kyoto-bananini"));
    assert!(ok.director_commands().any(
        |cmd| matches!(cmd, DirectorCommand::Apply(cfg) if cfg.track == "KY1".parse().unwrap())
    ));

    let err = h.zinc.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: Some(ConnectionId(0)),
            result: Err("unknown combo 'nope'".into()),
        }),
        &cx,
    );
    assert!(chat(&err)[0].contains("unknown combo 'nope'"));
    assert_eq!(err.timers().count(), 0);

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
#[allow(clippy::too_many_lines)]
fn loaner_grants_lowest_requirement_vehicles_when_driver_has_none() {
    use crate::services::server::ui::cars::{CarsContent, CarsOut};

    let mut h = Harness::with_bob("KY1");
    let fxo = LadderEntry {
        class: Some("TBO".into()),
        ..LadderEntry::unrestricted(Vehicle::Fxo)
    };
    let rb4 = LadderEntry {
        class: Some("TBO".into()),
        ..LadderEntry::unrestricted(Vehicle::Rb4)
    };
    let xrt = LadderEntry {
        class: Some("TBO".into()),
        ..LadderEntry::unrestricted(Vehicle::Xrt)
    };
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
        ZincComboMeta {
            combo_id: "tbo-only".into(),
            display_name: "KY1".into(),
            author: None,
            safety_mode: SafetyMode::Relaxed,
            min_safety_rating: Some(240),
            entries: vec![
                combo_entry("fxo", fxo, Some("TBO")),
                combo_entry("rb4", rb4, Some("TBO")),
                combo_entry("xrt", xrt, Some("TBO")),
            ],
        },
    );

    // At 0 pts, Bob has no qualifying vehicles at this venue: tied lowest (FXO, RB4) are loaners.
    let fxo_join = h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo));
    assert_spawns(&fxo_join);
    assert!(chat(&fxo_join)[0].contains("Loaner granted"));

    let rb4_join = h.join_req(BOB_UCID.0, Vehicle::Rb4, Some(&combo));
    assert_spawns(&rb4_join);
    assert!(chat(&rb4_join)[0].contains("Loaner granted"));

    // Higher-tier XRT remains locked.
    assert_rejects(&h.join_req(BOB_UCID.0, Vehicle::Xrt, Some(&combo)));

    // Garage topbar reflects loaner vs locked without spamming chat.
    let _ = h.feed_with(
        insim::insim::Cim {
            ucid: BOB_UCID,
            mode: insim::insim::CimMode::Garage(insim::insim::CimSubModeGarage::Info),
            ..Default::default()
        },
        Some(&combo),
    );
    assert_eq!(
        chat(&h.feed_with(
            Slc {
                ucid: BOB_UCID,
                cname: Vehicle::Fxo,
                ..Default::default()
            },
            Some(&combo),
        )),
        Vec::<String>::new()
    );
    let fxo_bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&combo)))
        .unwrap();
    assert!(fxo_bar.text.contains("Loaner"), "{}", fxo_bar.text);
    assert_eq!(
        chat(&h.feed_with(
            Slc {
                ucid: BOB_UCID,
                cname: Vehicle::Xrt,
                ..Default::default()
            },
            Some(&combo),
        )),
        Vec::<String>::new()
    );
    let xrt_bar = h
        .zinc
        .state()
        .garage_bar(BOB_UCID, &make_cx(&h.world, h.now, Some(&combo)))
        .unwrap();
    assert!(xrt_bar.text.contains("Locked"), "{}", xrt_bar.text);

    // One other driver has the same pair on loan, one owns both, and one fails the SR floor.
    for (id, name) in [(3, "alice"), (4, "charlie"), (5, "dan")] {
        let _ = h.feed(Ncn {
            ucid: ConnectionId(id),
            uname: name.into(),
            ..Default::default()
        });
    }
    h.zinc.state_mut().set_connected(ConnectionId(4), 120);
    h.zinc.state_mut().driver_mut(ConnectionId(5)).safety_rating = 230;

    // !cars marks loaners as available with "Loaner" access and counts them in the class summary.
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    let cx = make_cx(&h.world, h.now, Some(&combo));
    let overview = h.zinc.state().cars_page(BOB_UCID, &cx).unwrap();
    let CarsContent::Classes(classes) = overview.content else {
        panic!("expected class overview")
    };
    assert_eq!(classes[0].available, 2);
    assert_eq!(classes[0].total, 3);
    assert_eq!(classes[0].other_drivers, 2);

    let _ = h.zinc.update(
        Input::Msg(Msg::CarsNavigate(BOB_UCID, CarsOut::Class("TBO".into()))),
        &cx,
    );
    let vehicles = h.zinc.state().cars_page(BOB_UCID, &cx).unwrap();
    let CarsContent::Vehicles { rows, .. } = vehicles.content else {
        panic!("expected vehicle list")
    };
    assert_eq!(
        rows.iter()
            .map(|r| (r.available, r.access.as_str()))
            .collect::<Vec<_>>(),
        [(true, "Loaner"), (true, "Loaner"), (false, "Locked")]
    );

    // Once Bob unlocks FXO/RB4 (120 pts), joins succeed without loaner status.
    h.zinc.state_mut().set_connected(BOB_UCID, 120);
    let owned_join = h.join_req(BOB_UCID.0, Vehicle::Fxo, Some(&combo));
    assert_spawns(&owned_join);
    assert_eq!(chat(&owned_join), Vec::<String>::new());
}

#[test]
fn venue_announcement_includes_author_safety_and_deduplicates() {
    let mut h = Harness::with_bob("KY1X");
    let combo = zinc_combo(
        DirectorConfig::untimed("KY1X".parse().unwrap()),
        ZincComboMeta {
            display_name: "Lake Kyoto Loop".into(),
            author: Some("johnwalter1044".into()),
            safety_mode: SafetyMode::Relaxed,
            min_safety_rating: Some(300),
            ..combo_meta("lake-kyoto-loop", Vec::new())
        },
    );

    let track_changed = || {
        Input::World(insim_extra::world::WorldEvent::TrackChanged(
            insim_extra::world::event::TrackChanged {
                from: None,
                to: "KY1X".parse().unwrap(),
            },
        ))
    };
    let first = h.update(track_changed(), Some(&combo));
    assert_eq!(
        chat(&first),
        [
            "^3Venue: ^7Lake Kyoto Loop ^8by johnwalter1044 ^7- SR: ^6Relaxed^7, min SR ^33.00 (^3!cars^7)"
        ]
    );

    // Repeating the same combo doesn't double-announce.
    let second = h.update(track_changed(), Some(&combo));
    assert_eq!(chat(&second), Vec::<String>::new());
}

#[test]
fn join_request_rejected_while_director_is_setting_up() {
    let mut h = Harness::with_bob("KY1X");
    let stale_combo = zinc_combo(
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
    h.zinc.state_mut().active_combo = Some(stale_combo.clone());
    let req = Npl {
        ucid: BOB_UCID,
        nump: 0,
        cname: Vehicle::Xfg,
        ..Default::default()
    };

    // In lobby while setup is still in flight (DirectorPhase::SettingUp): refuse with a
    // setup message rather than a misleading car-restriction error from the
    // previous combo.
    let cx_setting_up = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::SettingUp,
        config: Some(&stale_combo.config),
        rounds: None,
    });
    let effects = h
        .zinc
        .update(Input::Packet(req.clone().into()), &cx_setting_up);
    assert_rejects(&effects);
    assert_eq!(chat(&effects), ["^3Setting up, please wait..."]);

    // Garage bar stays hidden while setup is in flight so drivers don't see
    // hints for the previous combo.
    let _ = h.feed(insim::insim::Cim {
        ucid: BOB_UCID,
        mode: insim::insim::CimMode::Garage(insim::insim::CimSubModeGarage::Info),
        ..Default::default()
    });
    let _ = h.feed(Slc {
        ucid: BOB_UCID,
        cname: Vehicle::Xfg,
        ..Default::default()
    });
    let cx_setting_up = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::SettingUp,
        config: Some(&stale_combo.config),
        rounds: None,
    });
    assert!(
        h.zinc
            .state()
            .garage_bar(BOB_UCID, &cx_setting_up)
            .is_none()
    );

    // Mid-race (DirectorPhase::Racing): normal join checks still run
    // (not blocked by the setup guard).
    h.start_race("KY1X", Some(&stale_combo));
    let cx_racing = Context::new(&h.world, h.now).with_director(DirectorStatus {
        phase: DirectorPhase::Racing { grace_until: None },
        config: Some(&stale_combo.config),
        rounds: None,
    });
    let race_req = Npl {
        ucid: BOB_UCID,
        nump: 0,
        cname: Vehicle::Uf1,
        ..Default::default()
    };
    let effects = h
        .zinc
        .update(Input::Packet(race_req.clone().into()), &cx_racing);
    assert_spawns(&effects);

    // Mid-race while ZINC is loading a rotation from DB: refuse with the
    // setup message.
    h.zinc.state_mut().set_loading_combo(true);
    let effects = h.zinc.update(Input::Packet(race_req.into()), &cx_racing);
    assert_rejects(&effects);
    assert_eq!(chat(&effects), ["^3Setting up, please wait..."]);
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
    assert!(
        effects
            .packets_sent()
            .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/spec bob"))
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercise voting eligibility, clicks, persistence and stale messages across rounds"
)]
fn round_votes_require_a_finish_and_close_the_row_on_first_vote() {
    use insim::insim::BtnStyleFlags;
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let bl1 = zinc_combo(
        DirectorConfig::untimed("BL1".parse().unwrap()).vehicles([Vehicle::Uf1]),
        combo_meta(
            "bl1",
            vec![combo_entry(
                "uf1",
                LadderEntry::unrestricted(Vehicle::Uf1),
                None,
            )],
        ),
    );
    h.start_race("BL1", Some(&bl1));
    h.spawn_bob(Vehicle::Uf1);
    let draw = |h: &Harness| {
        let mut screen = Screen::new(BOB_UCID);
        let mut pool = ClickIdPool::new();
        let packets = screen.render(&mut pool, h.now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, Some(&bl1)))
        });
        (screen, pool, packets)
    };
    assert!(h.zinc.state().round_vote(&h.world, BOB_UCID).is_none());
    assert!(
        !draw(&h)
            .2
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.bstyle.flags.contains(BtnStyleFlags::CLICK)))
    );
    let round = h.zinc.state().race.as_ref().unwrap().vote_round();
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: BOB_UCID,
            round,
            up: true,
        }),
        None,
    );
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    assert!(h.zinc.state().round_vote(&h.world, BOB_UCID).is_none());
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    assert_eq!(
        h.zinc.state().round_vote(&h.world, BOB_UCID),
        Some((round, None))
    );
    let _ = h.chat_cmd(BOB_UCID, "!cars");
    let (mut screen, mut pool, packets) = draw(&h);
    let buttons: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            Packet::Btn(btn) => Some(btn),
            _ => None,
        })
        .collect();
    let mut row: Vec<_> = buttons.iter().copied().filter(|btn| btn.t == 139).collect();
    row.sort_by_key(|btn| btn.l);
    let [question, yes, no] = row.as_slice() else {
        panic!("expected three buttons in the vote row: {row:?}");
    };
    assert_eq!(question.text, "Enjoyed this round?");
    assert_eq!(
        question.bstyle.colour,
        insim::insim::BtnStyleColour::SelectedText
    );
    assert_eq!(yes.text, "^2Yes");
    assert_eq!(no.text, "^1No");
    assert_eq!((question.w, yes.w, no.w), (30, 9, 9));
    assert!(row.iter().all(|btn| btn.h == 5));
    assert_eq!(question.l + question.w, yes.l);
    assert_eq!(yes.l + yes.w, no.l);
    assert_eq!(question.l, 41);
    assert_eq!(no.l + no.w, 89);
    assert!(!question.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert!(yes.bstyle.flags.contains(BtnStyleFlags::DARK));
    assert!(yes.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert!(no.bstyle.flags.contains(BtnStyleFlags::DARK));
    assert!(no.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert!(buttons.iter().any(|btn| btn.text.contains("Your licence")));

    // Countdown keeps its bottom anchor when the vote appears above it.
    let mut stacked_screen = Screen::new(BOB_UCID);
    let mut stacked_pool = ClickIdPool::new();
    let stacked = stacked_screen.render(&mut stacked_pool, h.now, |ui| {
        let cx = Context::new(&h.world, h.now).with_director(DirectorStatus {
            phase: DirectorPhase::Racing {
                grace_until: Some(h.now + Duration::from_secs(10)),
            },
            ..Default::default()
        });
        Service::view(&h.zinc, BOB_UCID, ui, &cx)
    });
    assert!(stacked.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "Enjoyed this round?" && b.t == 134 && b.l == 41)));
    assert!(stacked.iter().any(|p| matches!(p, Packet::Btn(b)
        if b.text == "^1Restart in 10s!" && b.t == 139 && b.l == 41)));

    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: no.clickid,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        let _ = h.update(Input::Msg(msg), None);
    }
    let after_vote = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    for btn in row {
        assert!(after_vote.iter().any(
            |packet| matches!(packet, Packet::Bfn(deleted) if deleted.clickid == btn.clickid)
        ));
    }
    assert_eq!(
        h.zinc.state().round_vote(&h.world, BOB_UCID),
        Some((round, Some(false)))
    );
    // A spectator cannot vote, even with a message for the current round.
    let _ = h.feed(Ncn {
        ucid: ConnectionId(3),
        uname: "spectator".into(),
        ..Default::default()
    });
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: ConnectionId(3),
            round,
            up: true,
        }),
        None,
    );
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: BOB_UCID,
            round,
            up: true,
        }),
        None,
    );
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    assert!(
        h.zinc
            .state()
            .vote_prompt(&make_cx(&h.world, h.now, None), BOB_UCID)
            .is_none()
    );
    // The vote survives leaving the car and disconnecting before recording.
    let _ = h.feed(Pll {
        plid: BOB_PLID,
        ..Default::default()
    });
    assert!(h.zinc.state().round_vote(&h.world, BOB_UCID).is_some());
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    h.end_to_practice("BL1");
    let recorded = h.records.try_recv().unwrap();
    assert_eq!((recorded.upvotes, recorded.downvotes), (0, 1));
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
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: BOB_UCID,
            round,
            up: true,
        }),
        None,
    );
    let (current_round, selected) = h.zinc.state().round_vote(&h.world, BOB_UCID).unwrap();
    assert_eq!(selected, None, "previous round's clicks must be ignored");
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: BOB_UCID,
            round: current_round,
            up: true,
        }),
        None,
    );
    h.end_to_practice("BL1");
    let recorded = h.records.try_recv().unwrap();
    assert_eq!((recorded.upvotes, recorded.downvotes), (1, 0));
}

#[test]
fn voting_row_expires_even_if_results_repeat() {
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    // The result may arrive after a finisher has already spectated.
    let _ = h.feed(Pll {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    let prompt = |h: &Harness| {
        h.zinc
            .state()
            .vote_prompt(&make_cx(&h.world, h.now, None), BOB_UCID)
    };
    let (round, deadline) = prompt(&h).unwrap();
    assert_eq!(deadline, h.now + Duration::from_secs(20));

    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    h.now += Duration::from_secs(19);
    let before = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    let vote_buttons: Vec<_> = before
        .iter()
        .filter_map(|packet| match packet {
            Packet::Btn(btn) if btn.t == 139 => Some(btn.clickid),
            _ => None,
        })
        .collect();
    assert_eq!(vote_buttons.len(), 3);
    assert_eq!(screen.redraw_at(), Some(deadline));

    h.now = deadline;
    let after = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    for id in vote_buttons {
        assert!(
            after
                .iter()
                .any(|packet| matches!(packet, Packet::Bfn(deleted) if deleted.clickid == id))
        );
    }
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    assert!(prompt(&h).is_none());
    let _ = h.update(
        Input::Msg(Msg::Vote {
            ucid: BOB_UCID,
            round,
            up: false,
        }),
        None,
    );
    h.end_to_practice("BL1");
    assert!(prompt(&h).is_none());
    let race = h.records.try_recv().unwrap();
    assert_eq!((race.upvotes, race.downvotes), (0, 0));
}

#[test]
fn ui_debug_is_private_and_sample_votes_do_not_record_votes() {
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    h.start_race("BL1", None);
    h.spawn_bob(Vehicle::Uf1);
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let _ = h.feed(res(RaceConfirmFlags::empty()));
    let _ = h.chat_cmd(BOB_UCID, "!uidebug");
    assert!(h.zinc.state().ui_preview(BOB_UCID));
    assert!(!h.zinc.state().ui_preview(ConnectionId(3)));
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    let buttons: Vec<_> = packets
        .iter()
        .filter_map(|p| match p {
            Packet::Btn(b) => Some(b),
            _ => None,
        })
        .collect();
    for text in [
        "UI preview",
        "Must pit",
        "^3Track changes in 24s",
        "^7Race 1/3 ^8| ^21234 pts ^8| ^7SR 2.50",
    ] {
        assert!(buttons.iter().any(|b| b.text == text), "missing {text}");
    }
    assert!(buttons.iter().all(|b| {
        let in_prompts = b.l >= 40 && b.l + b.w <= 90 && b.t + b.h <= 145;
        let in_topbar = b.t == 0 && b.h == 5 && b.l == 137 && b.w == 38;
        in_prompts || in_topbar
    }));
    assert_eq!(screen.redraw_at(), None, "preview is static");
    let yes = buttons.iter().find(|b| b.text == "^2Yes").unwrap();
    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: yes.clickid,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        assert!(matches!(msg, Msg::HideUiPreview(BOB_UCID)));
        let _ = h.update(Input::Msg(msg), None);
    }
    assert!(!h.zinc.state().ui_preview(BOB_UCID));
    assert_eq!(
        h.zinc.state().round_vote(&h.world, BOB_UCID).unwrap().1,
        None
    );
    let resumed = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    assert!(
        resumed
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.text == "Enjoyed this round?"))
    );
    let _ = h.chat_cmd(BOB_UCID, "!uidebug");
    let _ = h.chat_cmd(BOB_UCID, "!uidebug");
    assert!(!h.zinc.state().ui_preview(BOB_UCID));
    let _ = h.chat_cmd(BOB_UCID, "!uidebug");
    let _ = h.feed(Cnl {
        ucid: BOB_UCID,
        ..Default::default()
    });
    assert!(!h.zinc.state().ui_preview(BOB_UCID));
}

#[test]
fn practice_countdown_ticks_until_the_first_race() {
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let _ = h.feed(Rst {
        track: "BL1".parse().unwrap(),
        racelaps: RaceLaps::Practice,
        ..Default::default()
    });
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let ends_at = h.now + Duration::from_secs(30);
    for elapsed in [0, 1, 15, 29] {
        let now = h.now + Duration::from_secs(elapsed);
        let cx = Context::new(&h.world, now).with_director(DirectorStatus {
            phase: DirectorPhase::Practice { ends_at },
            rounds: Some((0, 3)),
            ..Default::default()
        });
        let packets = screen.render(&mut pool, now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &cx)
        });
        let remaining = 30 - elapsed;
        let expected = if remaining <= 15 {
            format!("^1Practice - race starts in {remaining}s!")
        } else {
            format!("Practice - race starts in {remaining}s")
        };
        assert!(packets.iter().any(|p| matches!(p, Packet::Btn(b)
            if b.text == expected && (b.l, b.t, b.w, b.h) == (41, 139, 48, 5))));
        assert_eq!(screen.redraw_at(), Some(now + Duration::from_secs(1)));
    }
    h.now = ends_at;
    h.start_race("BL1", None);
    let cx = Context::new(&h.world, h.now).with_director(DirectorStatus::default());
    let packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &cx)
    });
    assert!(packets.iter().any(|p| matches!(p, Packet::Bfn(_))));
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.t > 0))
    );
    assert_eq!(screen.redraw_at(), Some(h.now + Duration::from_secs(10)));
}

#[test]
fn topbar_is_single_button_and_prioritizes_status() {
    use insim::insim::BtnStyleFlags;
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let track = "BL1".parse().unwrap();
    let combo = named_combo(track, "Blackwood GP");
    h.zinc.state_mut().active_combo = Some(combo.clone());
    let director = DirectorStatus {
        phase: DirectorPhase::Ready {
            next: NextStage::Race,
        },
        config: Some(&combo.config),
        rounds: Some((2, 3)),
    };
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let mut render_at = |secs: u64, status: DirectorStatus<'_>| {
        let now = h.now + Duration::from_secs(secs);
        let cx = Context::new(&h.world, now).with_director(status);
        let packets = screen.render(&mut pool, now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &cx)
        });
        let buttons: Vec<_> = packets
            .into_iter()
            .filter_map(|p| match p {
                Packet::Btn(b) if b.t == 0 => Some(b),
                _ => None,
            })
            .collect();
        (buttons, screen.redraw_at())
    };

    // In the lobby (no session), the topbar includes the Available vehicles button
    // beside the status pill, aligned to the same right edge as the garage bar.
    let (initial, deadline) = render_at(0, director);
    assert_eq!(initial.len(), 2);
    let cars_btn = initial
        .iter()
        .find(|b| b.bstyle.flags.contains(BtnStyleFlags::CLICK))
        .unwrap();
    let status_btn = initial
        .iter()
        .find(|b| !b.bstyle.flags.contains(BtnStyleFlags::CLICK))
        .unwrap();
    assert_eq!(
        (cars_btn.l, cars_btn.t, cars_btn.w, cars_btn.h),
        (129, 0, 30, 5)
    );
    assert_eq!(
        (status_btn.l, status_btn.t, status_btn.w, status_btn.h),
        (160, 0, 38, 5)
    );
    assert!(status_btn.bstyle.flags.contains(BtnStyleFlags::LIGHT));
    assert!(!status_btn.bstyle.flags.contains(BtnStyleFlags::DARK));
    assert!(!status_btn.bstyle.flags.contains(BtnStyleFlags::CLICK));
    assert_eq!(status_btn.text, "^7Race 3/3 ^8| ^20 pts ^8| ^7SR 2.50");
    assert_eq!(deadline, Some(h.now + Duration::from_secs(10)));

    let (unlock_flip, deadline) = render_at(10, director);
    assert_eq!(unlock_flip.len(), 1);
    assert!(unlock_flip[0].text.starts_with("^8Next (+1pts): ^3"));
    assert_eq!(deadline, Some(h.now + Duration::from_secs(20)));

    let (status_again, deadline) = render_at(20, director);
    assert_eq!(status_again[0].text, "^7Race 3/3 ^8| ^20 pts ^8| ^7SR 2.50");
    assert_eq!(deadline, Some(h.now + Duration::from_secs(30)));

    let (cmds_flip, deadline) = render_at(30, director);
    assert_eq!(cmds_flip[0].text, "^8Type ^3!help ^8for commands");
    assert_eq!(deadline, Some(h.now + Duration::from_secs(40)));

    let (status_again, _) = render_at(40, director);
    assert_eq!(status_again[0].text, "^7Race 3/3 ^8| ^20 pts ^8| ^7SR 2.50");

    let (brand_flip, _) = render_at(50, director);
    assert_eq!(brand_flip[0].text, "^8Visit ^7lfspla^3.net");

    let (status_again, _) = render_at(60, director);
    assert_eq!(status_again[0].text, "^7Race 3/3 ^8| ^20 pts ^8| ^7SR 2.50");

    let (wrap_flip, _) = render_at(70, director);
    assert!(wrap_flip[0].text.starts_with("^8Next (+1pts): ^3"));

    // Once a session starts, shift left to clear LFS's lap/position counter.
    drop(render_at);
    h.start_race("BL1", Some(&combo));
    let cx = Context::new(&h.world, h.now + Duration::from_secs(70)).with_director(director);
    let packets = screen.render(&mut pool, h.now + Duration::from_secs(70), |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &cx)
    });
    let on_track: Vec<_> = packets
        .into_iter()
        .filter_map(|p| match p {
            Packet::Btn(b) if b.t == 0 => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(on_track.len(), 1);
    assert_eq!(
        (on_track[0].l, on_track[0].t, on_track[0].w, on_track[0].h),
        (137, 0, 38, 5)
    );
}

#[test]
fn help_buttons_execute_commands_and_replace_the_dialog() {
    use insim::insim::BtnStyleFlags;
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().motd = Some(Motd::new(&crate::settings::MotdSettings {
        title: "Welcome".into(),
        lines: Vec::new(),
        button: None,
    }));
    for command_name in ["cars", "rank", "top", "motd", "uidebug"] {
        let effects = h.chat_cmd(BOB_UCID, "!help");
        assert!(
            chat(&effects).is_empty(),
            "help no longer lists commands in chat"
        );
        let mut screen = Screen::new(BOB_UCID);
        let mut pool = ClickIdPool::new();
        let packets = screen.render(&mut pool, h.now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
        });
        let buttons: Vec<_> = packets
            .iter()
            .filter_map(|p| match p {
                Packet::Btn(b) => Some(b),
                _ => None,
            })
            .collect();
        assert!(
            buttons
                .iter()
                .all(|b| u16::from(b.t) + u16::from(b.h) <= 200)
        );
        assert!(
            !buttons
                .iter()
                .any(|b| b.text.contains("!rotate") || b.text.contains("!xp"))
        );
        let prefix = format!("!{command_name}");
        let button = buttons
            .iter()
            .find(|b| b.text.starts_with(&prefix) && b.bstyle.flags.contains(BtnStyleFlags::CLICK))
            .unwrap();
        for msg in screen.handle(
            &Btc {
                ucid: BOB_UCID,
                clickid: button.clickid,
                ..Default::default()
            }
            .into(),
            &mut pool,
        ) {
            let _ = h.update(Input::Msg(msg), None);
        }
        let expected = match command_name {
            "cars" => Some(Panel::Cars),
            "rank" => Some(Panel::Rank),
            "top" => Some(Panel::Top),
            "motd" => Some(Panel::Welcome),
            _ => None,
        };
        assert_eq!(
            h.zinc.state().dialog(BOB_UCID).map(OpenDialog::panel),
            expected
        );
        if command_name == "uidebug" {
            assert!(h.zinc.state().ui_preview(BOB_UCID));
        }
        let stale = h.update(
            Input::Msg(Msg::HelpCommand(BOB_UCID, Cmd::Rotate { combo: None })),
            None,
        );
        assert!(
            stale.is_empty(),
            "help clicks are ignored after navigating away"
        );
    }
    let _ = h.chat_cmd(BOB_UCID, "!help");
    let _ = h.chat_cmd(BOB_UCID, "!help");
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
    let _ = h.chat_cmd(BOB_UCID, "!help");
    let _ = h.update(Input::Msg(Msg::Close(Panel::Help, BOB_UCID)), None);
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
}

#[test]
fn help_admin_buttons_recheck_permissions_when_clicked() {
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    let mut h = Harness::with_bob("BL1");
    let connection = |admin| Ncn {
        ucid: BOB_UCID,
        uname: "bob".into(),
        admin,
        ..Default::default()
    };
    let _ = h.world.apply(&connection(true).into());
    let _ = h.chat_cmd(BOB_UCID, "!help");
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let packets = screen.render(&mut pool, h.now, |ui| {
        Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, None))
    });
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, Packet::Btn(b) if b.text.starts_with("!xp")))
    );
    let rotate = packets
        .iter()
        .find_map(|p| match p {
            Packet::Btn(b) if b.text.starts_with("!rotate -") => Some(b.clickid),
            _ => None,
        })
        .unwrap();
    let _ = h.world.apply(&connection(false).into());
    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: rotate,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        let effects = h.update(Input::Msg(msg), None);
        assert!(effects.director_commands().next().is_none());
        assert!(
            chat(&effects)
                .iter()
                .any(|text| text.contains("admins only"))
        );
    }
    assert!(matches!(
        h.zinc.state().dialog(BOB_UCID),
        Some(OpenDialog::Help)
    ));
    let _ = h.world.apply(&connection(true).into());
    for msg in screen.handle(
        &Btc {
            ucid: BOB_UCID,
            clickid: rotate,
            ..Default::default()
        }
        .into(),
        &mut pool,
    ) {
        let effects = h.update(Input::Msg(msg), None);
        assert!(
            chat(&effects)
                .iter()
                .any(|text| text.contains("not connected to a database"))
        );
    }
    assert!(h.zinc.state().dialog(BOB_UCID).is_none());
}

#[test]
#[allow(clippy::too_many_lines)]
fn garage_topbar_shows_always_on_variants_and_navigates() {
    use insim::{
        identifiers::ClickId,
        insim::{Btn, BtnInst, BtnStyleFlags, Cim, CimMode, CimSubModeGarage, CimSubModeNormal},
    };
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};
    use std::collections::HashMap;

    fn draw(
        h: &mut Harness,
        screen: &mut Screen<Msg>,
        pool: &mut ClickIdPool,
        combo: Option<&ZincCombo>,
        buttons: &mut HashMap<ClickId, Btn>,
    ) {
        h.zinc.state_mut().active_combo = combo.cloned();
        for packet in screen.render(pool, h.now, |ui| {
            Service::view(&h.zinc, BOB_UCID, ui, &make_cx(&h.world, h.now, combo))
        }) {
            match packet {
                Packet::Btn(btn) => {
                    assert!(u16::from(btn.t) + u16::from(btn.h) <= 200, "{btn:?}");
                    assert!(u16::from(btn.l) + u16::from(btn.w) <= 200, "{btn:?}");
                    buttons.insert(btn.clickid, btn);
                }
                Packet::Bfn(bfn) => {
                    buttons.remove(&bfn.clickid);
                }
                _ => {}
            }
        }
    }

    fn click(
        h: &mut Harness,
        screen: &mut Screen<Msg>,
        pool: &mut ClickIdPool,
        buttons: &HashMap<ClickId, Btn>,
        label: &str,
        combo: Option<&ZincCombo>,
    ) {
        let clickid = buttons
            .values()
            .find(|btn| btn.text == label && btn.bstyle.flags.contains(BtnStyleFlags::CLICK))
            .unwrap_or_else(|| panic!("missing clickable {label}"))
            .clickid;
        for msg in screen.handle(
            &Btc {
                ucid: BOB_UCID,
                clickid,
                ..Default::default()
            }
            .into(),
            pool,
        ) {
            let _ = h.update(Input::Msg(msg), combo);
        }
    }

    let restricted = LadderEntry {
        vehicle: Vehicle::Uf1,
        handicap: Handicap::new(40, 10),
        tyres: TyreChoices(vec![TyreCompound::R2, TyreCompound::R3]),
        ..LadderEntry::unrestricted(Vehicle::Uf1)
    };
    let unrestricted = LadderEntry::unrestricted(Vehicle::Uf1);
    let xfg = LadderEntry::unrestricted(Vehicle::Xfg);
    let mut h = Harness::with_bob("BL1");
    h.zinc.state_mut().ladder = Ladder::from_entries([
        (0, restricted.clone()),
        (500, unrestricted.clone()),
        (0, xfg.clone()),
    ]);
    let combo = zinc_combo(
        DirectorConfig::untimed(Track::Bl1),
        ZincComboMeta {
            combo_id: "bl1-uf1".into(),
            display_name: "BL1".into(),
            author: None,
            min_safety_rating: None,
            safety_mode: SafetyMode::default(),
            entries: vec![
                ZincComboEntry {
                    zinc_vehicle_id: "uf1-open".into(),
                    entry: unrestricted,
                },
                ZincComboEntry {
                    zinc_vehicle_id: "uf1-cup".into(),
                    entry: restricted,
                },
                ZincComboEntry {
                    zinc_vehicle_id: "xfg".into(),
                    entry: xfg,
                },
            ],
        },
    );
    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let mut buttons = HashMap::new();

    // Normal mode: standard topbar, not always-on.
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert!(
        buttons
            .values()
            .all(|btn| !btn.inst.contains(BtnInst::ALWAYSON))
    );

    // Entering garage before selecting a car prompts to pick a car with ALWAYSON.
    let _ = h.feed_with(
        Cim {
            ucid: BOB_UCID,
            mode: CimMode::Garage(CimSubModeGarage::Info),
            ..Default::default()
        },
        Some(&combo),
    );
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert_eq!(buttons.len(), 1);
    let prompt = buttons.values().next().unwrap();
    assert!(prompt.inst.contains(BtnInst::ALWAYSON));
    assert!(prompt.text.contains("Select a car"), "{}", prompt.text);

    // Selecting UF1 (2 variants: unlocked cup first, locked unrestricted second)
    // renders clickable ALWAYSON < and > buttons and starts on the available one.
    let _ = h.feed_with(
        Slc {
            ucid: BOB_UCID,
            cname: Vehicle::Uf1,
            ..Default::default()
        },
        Some(&combo),
    );
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert_eq!(buttons.len(), 3);
    assert!(
        buttons
            .values()
            .all(|btn| btn.inst.contains(BtnInst::ALWAYSON))
    );
    let text = buttons
        .values()
        .find(|btn| !btn.bstyle.flags.contains(BtnStyleFlags::CLICK))
        .unwrap();
    assert!(text.text.contains("UF1"), "{}", text.text);
    assert!(text.text.contains("(1/2)"), "{}", text.text);
    assert!(text.text.contains("40kg"), "{}", text.text);
    assert!(text.text.contains("10%"), "{}", text.text);
    assert!(text.text.contains("R2, R3"), "{}", text.text);
    assert!(text.text.contains("Available"), "{}", text.text);

    // Clicking ">" moves to the second (locked) variant.
    click(&mut h, &mut screen, &mut pool, &buttons, ">", Some(&combo));
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    let text = buttons
        .values()
        .find(|btn| !btn.bstyle.flags.contains(BtnStyleFlags::CLICK))
        .unwrap();
    assert!(text.text.contains("(2/2)"), "{}", text.text);
    assert!(text.text.contains("Unrestricted"), "{}", text.text);
    assert!(text.text.contains("Locked (500 pts)"), "{}", text.text);

    // Clicking ">" again wraps back to 1/2, and "<" wraps to 2/2.
    click(&mut h, &mut screen, &mut pool, &buttons, ">", Some(&combo));
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert!(
        buttons
            .values()
            .any(|btn| btn.text.contains("(1/2)") && btn.text.contains("Available"))
    );
    click(&mut h, &mut screen, &mut pool, &buttons, "<", Some(&combo));
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert!(
        buttons
            .values()
            .any(|btn| btn.text.contains("(2/2)") && btn.text.contains("Locked"))
    );

    // Switching to a single-variant car in CarSelect hides < / > and shows a single bar.
    let _ = h.feed_with(
        Cim {
            ucid: BOB_UCID,
            mode: CimMode::CarSelect,
            ..Default::default()
        },
        Some(&combo),
    );
    let _ = h.feed_with(
        Slc {
            ucid: BOB_UCID,
            cname: Vehicle::Xfg,
            ..Default::default()
        },
        Some(&combo),
    );
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert_eq!(buttons.len(), 1);
    let single = buttons.values().next().unwrap();
    assert!(single.inst.contains(BtnInst::ALWAYSON));
    assert!(single.text.contains("XFG"), "{}", single.text);
    assert!(single.text.contains("Available"), "{}", single.text);

    // Selecting a disallowed car shows the venue refusal.
    let _ = h.feed_with(
        Slc {
            ucid: BOB_UCID,
            cname: Vehicle::Fbm,
            ..Default::default()
        },
        Some(&combo),
    );
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert_eq!(buttons.len(), 1);
    assert!(
        buttons
            .values()
            .next()
            .unwrap()
            .text
            .contains("not allowed on this venue")
    );

    // Leaving the garage restores the normal non-ALWAYSON lobby topbar.
    let _ = h.feed_with(
        Cim {
            ucid: BOB_UCID,
            mode: CimMode::Normal(CimSubModeNormal::Normal),
            ..Default::default()
        },
        Some(&combo),
    );
    draw(&mut h, &mut screen, &mut pool, Some(&combo), &mut buttons);
    assert_eq!(buttons.len(), 2);
    assert!(
        buttons
            .values()
            .all(|btn| !btn.inst.contains(BtnInst::ALWAYSON))
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercise warmup, grace, settle and rotation countdowns in one garage view"
)]
fn garage_topbar_shows_always_on_countdown_next_to_vehicle_bar() {
    use insim::{
        Packet,
        insim::{Btn, BtnInst, Cim, CimMode, CimSubModeGarage, Fin, Slc},
    };
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    use crate::services::server::ui::topbar::{GARAGE_COUNTDOWN_WIDTH, GARAGE_WIDTH};

    let mut h = Harness::with_bob("BL1");
    let track = "BL1".parse().unwrap();
    let combo = zinc_combo(
        DirectorConfig::untimed(track),
        ZincComboMeta {
            display_name: "Blackwood GP".into(),
            ..combo_meta(
                "bl1-gp",
                vec![combo_entry(
                    "xfg",
                    LadderEntry::unrestricted(Vehicle::Xfg),
                    None,
                )],
            )
        },
    );
    let _ = h.feed_with(
        Cim {
            ucid: BOB_UCID,
            mode: CimMode::Garage(CimSubModeGarage::Info),
            ..Default::default()
        },
        Some(&combo),
    );
    let _ = h.feed_with(
        Slc {
            ucid: BOB_UCID,
            cname: Vehicle::Xfg,
            ..Default::default()
        },
        Some(&combo),
    );

    let mut screen = Screen::new(BOB_UCID);
    let mut pool = ClickIdPool::new();
    let mut buttons: HashMap<insim::identifiers::ClickId, Btn> = HashMap::new();
    let render = |h: &Harness,
                  now: Instant,
                  director: DirectorStatus<'_>,
                  screen: &mut Screen<Msg>,
                  pool: &mut ClickIdPool,
                  buttons: &mut HashMap<insim::identifiers::ClickId, Btn>| {
        let cx = Context::new(&h.world, now).with_director(director);
        let packets = screen.render(pool, now, |ui| Service::view(&h.zinc, BOB_UCID, ui, &cx));
        for packet in packets {
            match packet {
                Packet::Btn(btn) => {
                    let _ = buttons.insert(btn.clickid, btn);
                }
                Packet::Bfn(bfn) => {
                    let _ = buttons.remove(&bfn.clickid);
                }
                _ => {}
            }
        }
    };
    let find_countdown = |buttons: &HashMap<insim::identifiers::ClickId, Btn>| {
        buttons
            .values()
            .find(|btn| btn.t == 0 && u16::from(btn.w) == GARAGE_COUNTDOWN_WIDTH)
            .cloned()
    };
    let find_vehicle_bar = |buttons: &HashMap<insim::identifiers::ClickId, Btn>| {
        buttons
            .values()
            .find(|btn| btn.t == 0 && u16::from(btn.w) == GARAGE_WIDTH)
            .cloned()
    };

    // Warmup > 15s: non-urgent ALWAYSON badge next to the vehicle bar.
    let _ = h.feed(Rst {
        track,
        racelaps: RaceLaps::Practice,
        ..Default::default()
    });
    let ends_at = h.now + Duration::from_secs(40);
    let warmup = DirectorStatus {
        phase: DirectorPhase::Practice { ends_at },
        config: Some(&combo.config),
        rounds: Some((0, 3)),
    };
    render(&h, h.now, warmup, &mut screen, &mut pool, &mut buttons);
    let badge = find_countdown(&buttons).expect("garage warmup badge");
    let vehicle_bar = find_vehicle_bar(&buttons).expect("garage vehicle bar");
    assert!(badge.inst.contains(BtnInst::ALWAYSON));
    assert_eq!(badge.l + badge.w + 1, vehicle_bar.l);
    assert_eq!(badge.text, "^3Race starts in 40s");

    // Warmup <= 15s: switches to urgent red.
    render(
        &h,
        h.now + Duration::from_secs(30),
        warmup,
        &mut screen,
        &mut pool,
        &mut buttons,
    );
    assert_eq!(
        find_countdown(&buttons).unwrap().text,
        "^1Race starts in 10s!"
    );

    // Post-race grace while someone is still racing: "up to Xs".
    let _ = h.feed(Rst {
        track,
        racelaps: RaceLaps::Laps(3),
        ..Default::default()
    });
    h.spawn_bob(Vehicle::Xfg);
    let grace = DirectorStatus {
        phase: DirectorPhase::Racing {
            grace_until: Some(h.now + Duration::from_secs(120)),
        },
        config: Some(&combo.config),
        rounds: Some((0, 3)),
    };
    render(&h, h.now, grace, &mut screen, &mut pool, &mut buttons);
    let badge = find_countdown(&buttons).expect("garage grace badge");
    assert!(badge.inst.contains(BtnInst::ALWAYSON));
    assert_eq!(badge.text, "^3Restart in up to 120s");

    // Once everyone finishes and timer drops to 10s: urgent red without "up to".
    let _ = h.feed(Fin {
        plid: BOB_PLID,
        ..Default::default()
    });
    let settled = DirectorStatus {
        phase: DirectorPhase::Racing {
            grace_until: Some(h.now + Duration::from_secs(10)),
        },
        ..grace
    };
    render(&h, h.now, settled, &mut screen, &mut pool, &mut buttons);
    assert_eq!(find_countdown(&buttons).unwrap().text, "^1Restart in 10s!");

    // On the last race, wording reflects track change.
    let last_race = DirectorStatus {
        rounds: Some((2, 3)),
        ..settled
    };
    render(&h, h.now, last_race, &mut screen, &mut pool, &mut buttons);
    assert_eq!(find_countdown(&buttons).unwrap().text, "^1Track in 10s!");
}

#[test]
fn director_events_announce_on_ready_and_apply_rotated_combo() {
    use insim_extra::director::{DirectorEvent, RaceEnded, Ready};

    let mut h = Harness::with_bob("BL1");
    let current = named_combo("BL1".parse().unwrap(), "Blackwood GP");
    let next = named_combo("SO1".parse().unwrap(), "South City Classic");
    h.zinc.state_mut().active_combo = Some(current);

    // DirectorEvent::Ready announces the active venue once.
    let ready = h.update(
        Input::Director(DirectorEvent::Ready(Ready {
            next: NextStage::Race,
        })),
        None,
    );
    assert!(
        chat(&ready)
            .iter()
            .any(|msg| msg.contains("^3Venue: ^7Blackwood GP"))
    );
    let ready_again = h.update(
        Input::Director(DirectorEvent::Ready(Ready {
            next: NextStage::Race,
        })),
        None,
    );
    assert_eq!(chat(&ready_again), Vec::<String>::new());

    // Non-final RaceEnded does not rotate.
    let mid = h.update(
        Input::Director(DirectorEvent::RaceEnded(RaceEnded {
            round: 1,
            total: Some(2),
        })),
        None,
    );
    assert!(mid.director_commands().next().is_none());

    // Automatic RotateLoaded(Ok) applies the new combo and updates active_combo.
    let rotated = h.update(
        Input::Msg(Msg::RotateLoaded {
            ucid: None,
            result: Ok(next),
        }),
        None,
    );
    assert!(rotated.director_commands().any(
        |cmd| matches!(cmd, DirectorCommand::Apply(cfg) if cfg.track == "SO1".parse().unwrap())
    ));
    assert_eq!(
        h.zinc.state().active_combo.as_ref().unwrap().config.track,
        "SO1".parse().unwrap()
    );
}
