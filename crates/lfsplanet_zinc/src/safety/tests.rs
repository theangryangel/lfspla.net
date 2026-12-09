use super::*;

fn incident(kind: IncidentKind, lap: Option<u16>, closing_speed: Option<f32>) -> ScoringIncident {
    ScoringIncident {
        kind,
        lap,
        closing_speed,
        other: None,
        occurred_at: None,
    }
}

fn clean_finish(laps_done: u16) -> ScoringEntry {
    ScoringEntry {
        status: EntryStatus::Finished,
        confirm: Some(RaceConfirmFlags::CONFIRMED),
        laps_done,
        race_time: Some(Duration::from_secs(u64::from(laps_done) * 60)),
        best_lap: Some(Duration::from_secs(60)),
        incidents: Vec::new(),
    }
}

fn with_incidents(incidents: Vec<ScoringIncident>) -> ScoringEntry {
    ScoringEntry {
        incidents,
        ..clean_finish(5)
    }
}

fn dnf(incidents: Vec<ScoringIncident>) -> ScoringEntry {
    ScoringEntry {
        status: EntryStatus::Dnf,
        confirm: None,
        laps_done: 0,
        race_time: None,
        best_lap: None,
        incidents,
    }
}

#[test]
fn clean_race_scales_with_grid_and_allows_reduced_solo_recovery() {
    // 5 clean min (20) + clean finish (12) = 32 before grid scaling.
    for (starters, expected) in [(0, 0), (1, 8), (2, 16), (3, 24), (4, 24), (6, 32), (10, 40)] {
        assert_eq!(
            compute_race_delta(SafetyMode::Standard, starters, &clean_finish(5)),
            expected,
            "grid size {starters}",
        );
    }
    // Object hits never penalise safety rating.
    let obj_hit = with_incidents(vec![incident(IncidentKind::ObjectHit, Some(3), Some(25.0))]);
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &obj_hit), 32);
}

#[test]
fn time_weighted_credit_equalises_short_oval_and_long_gp_circuit() {
    // 12-lap oval (30s/lap = 6 min) vs 4-lap GP circuit (90s/lap = 6 min).
    let oval = ScoringEntry {
        laps_done: 12,
        race_time: Some(Duration::from_secs(360)),
        best_lap: Some(Duration::from_secs(30)),
        ..clean_finish(12)
    };
    let gp = ScoringEntry {
        laps_done: 4,
        race_time: Some(Duration::from_secs(360)),
        best_lap: Some(Duration::from_secs(90)),
        ..clean_finish(4)
    };
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 6, &oval),
        compute_race_delta(SafetyMode::Standard, 6, &gp)
    );
}

#[test]
fn contact_cooldown_merges_rapid_burst_keeping_peak_speed() {
    let t0 = OffsetDateTime::now_utc();
    let hit = |speed, ms| ScoringIncident {
        kind: IncidentKind::Collision,
        lap: Some(2),
        closing_speed: Some(speed),
        other: Some("amy".into()),
        occurred_at: Some(t0 + time::Duration::milliseconds(ms)),
    };
    let entry = with_incidents(vec![hit(2.0, 0), hit(6.0, 800), hit(1.0, 1_600)]);
    // All three merge into one 6.0 m/s collision (-16), with 4 clean min (+16) -> 0.
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &entry), 0);
}

#[test]
fn safety_modes_adjust_penalties_and_suspend_scoring() {
    let light_bump = with_incidents(vec![incident(IncidentKind::Collision, Some(2), Some(2.5))]);
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &light_bump), 8);
    assert_eq!(compute_race_delta(SafetyMode::Relaxed, 6, &light_bump), 32);

    let heavy_hit = with_incidents(vec![incident(IncidentKind::Collision, Some(2), Some(15.0))]);
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &heavy_hit), -12);
    assert_eq!(compute_race_delta(SafetyMode::Relaxed, 6, &heavy_hit), 2);
    assert_eq!(compute_race_delta(SafetyMode::Suspended, 8, &heavy_hit), 0);
    assert_eq!(
        compute_race_delta(SafetyMode::Suspended, 8, &clean_finish(5)),
        0
    );

    assert_eq!(
        incident_points(SafetyMode::Standard, IncidentKind::Collision, Some(6.0)),
        4
    );
    assert_eq!(
        incident_points(SafetyMode::Relaxed, IncidentKind::Collision, Some(2.5)),
        0
    );
    assert_eq!(
        incident_points(SafetyMode::Suspended, IncidentKind::Penalty, None),
        0
    );
}

#[test]
fn blue_flag_yield_grants_bonus_and_caps_per_race() {
    let entry = with_incidents(vec![
        incident(IncidentKind::BlueFlagYield, Some(2), None);
        5
    ]);
    // 5 clean min (20) + clean finish (12) + capped yield (9) = +41.
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &entry), 41);
}

#[test]
fn incident_tainted_dnf_penalises_more_than_clean_dnf() {
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 6, &dnf(vec![])),
        -3
    );
    let rage_quit = dnf(vec![incident(IncidentKind::Collision, Some(1), Some(6.0))]);
    // -16 collision + -15 tainted DNF = -31.
    assert_eq!(compute_race_delta(SafetyMode::Standard, 6, &rage_quit), -31);
}

#[test]
fn clamping_and_formatting_work_at_bounds() {
    assert_eq!(apply_delta(SAFETY_NEUTRAL, 18), 268);
    assert_eq!(apply_delta(490, 50), SAFETY_MAX);
    assert_eq!(apply_delta(10, -50), SAFETY_MIN);
    assert_eq!(format_rating(250), "2.50");
    assert_eq!(format_rating(5), "0.05");
    assert_eq!(format_delta(18), "+0.18");
    assert_eq!(format_delta(-35), "-0.35");
    assert_eq!(format_delta(0), "0.00");
}

#[test]
fn increased_clean_credit_still_caps_time_and_total_race_gain() {
    // Time credit stops at +0.30; a clean finish adds +0.12.
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 6, &clean_finish(30)),
        42
    );
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 1, &clean_finish(30)),
        11
    );
    let long_clean_race = ScoringEntry {
        incidents: vec![incident(IncidentKind::BlueFlagYield, Some(2), None); 5],
        ..clean_finish(30)
    };
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 10, &long_clean_race),
        50
    );
    assert_eq!(
        compute_race_delta(SafetyMode::Suspended, 1, &long_clean_race),
        0
    );
}

#[test]
fn solo_recovery_requires_completed_laps_and_keeps_incident_penalties() {
    assert_eq!(
        compute_race_delta(SafetyMode::Standard, 1, &clean_finish(0)),
        0
    );
    let incident = with_incidents(vec![incident(IncidentKind::Collision, Some(2), Some(15.0))]);
    // Four clean minutes earn +0.04 at solo scale; severe contact still costs -0.28.
    assert_eq!(compute_race_delta(SafetyMode::Standard, 1, &incident), -24);
}
