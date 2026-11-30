# ZINC Safety Rating

ZINC tracks an Airio/iRacing-inspired **Safety Rating (SR)** for every human driver, alongside ZINC points.

- **Scale**: `0.00` to `4.99`, stored in PostgreSQL as signed/clamped hundredths (`0..=499`).
- **Starting value**: `2.50` (`250`, neutral) before a driver's first recorded race.
- **Per-race persistence**: Each `zinc_round_entry` stores both `safety_delta` (signed hundredths earned or lost in that race) and `safety_after` (the driver's clamped `0..=499` rating after that race). Clamping happens after every race so hitting `0.00` or `4.99` never accumulates invisible debt or surplus.
- **Single-race clamp**: A single race's `safety_delta` is clamped to `-1.00..=+0.50` (`-100..=+50`).

The scoring implementation lives in `crates/lfsplanet_zinc/src/safety.rs`, live InSim tracking in `crates/lfsplanet_zinc/src/services/server/zinc/race.rs` and `mod.rs`, and persistence in `crates/lfsplanet_zinc/src/services/record/mod.rs`.

## Safety modes (`SafetyMode`)

Tracks and combos can relax or suspend safety rules for events where close contact is expected (e.g. RallyX or banger/bump-and-jump layouts).

| Mode                   | Effect                                                                                                                                            |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `standard` _(default)_ | Full SR gains/penalties and `17x` incident cap (`12x` warning).                                                                                   |
| `relaxed`              | Light contact (`< 3.5 m/s`) is ignored; heavier contact and yellow-flag penalties are halved; `25x` incident cap (`18x` warning).                 |
| `suspended`            | Incidents are still logged to `zinc_incident`, but `safety_delta` is always `0.00`, live `x`-point warnings are off, and no incident cap applies. |

Configure `safety` on a `ZincTrack` (default for that circuit) and optionally override it on a `ZincCombo`:

```yaml
# assets/zinc/tracks/bl3.yaml
kind: ZincTrack
track: BL3
safety: relaxed
```

```yaml
# assets/zinc/combos/bump-and-jump.yaml
kind: ZincCombo
track: bl3
safety: suspended
```

The resolved `safety_mode` is snapshotted onto `zinc_round` when each race is written so historical races retain the rules they ran under.

## Minimum Safety Rating requirements

`zinc_vehicle` and `zinc_combo` have an optional `min_safety_rating` (`0.00..=4.99`). A missing requirement adds no restriction; meeting the configured value exactly is sufficient. Both the vehicle variant and the active combo requirement must be met, alongside the vehicle's points and handicap requirements. These checks apply in all safety modes, including `suspended`.

Requirements are checked on each human join request, including requests waiting for a driver's database lookup. Garage selection hints and join refusals explain the required and current SR. The selected variant's requirement applies even when another variant of the same base car has a lower requirement. Single-variant combos use the handicap applied automatically by RaceDirector.

Points remain earned permanently, but access to an SR-gated vehicle or combo depends on current SR. Falling below a requirement blocks subsequent joins; it does not remove a driver from an ongoing race. Regaining the required SR restores access without earning those points again. Unconfigured vehicles and combos remain available to recover SR.

## Earning Safety Rating

Positive SR gains are scaled by the number of human starters in the race so solo hotlapping cannot farm SR and populated multiplayer grids reward clean driving more:

| Human starters | Gain multiplier |
| -------------- | --------------- |
| `1` (solo)     | `0.00x`         |
| `2`            | `0.50x`         |
| `3`-`4`        | `0.75x`         |
| `5`-`8`        | `1.00x`         |
| `9+`           | `1.25x`         |

Before grid-size scaling, gains come from three sources:

1. **Time-weighted clean driving**: `+0.025` per clean driving minute, capped at `+0.25` per race.
   - Clean driving minutes equal `(driving_seconds / 60.0) * (clean_laps / laps_done)`, where a lap is dirty if the driver incurred a scored negative incident on it.
   - `driving_seconds` uses `race_time` when available, falls back to `best_lap * laps_done` (e.g. for DNFs who completed laps), and falls back to `60s * laps_done` if no timing data exists. This keeps SR gains fair between short ovals and long GP circuits.
2. **Clean race finish**: `+0.08` for finishing (`status = finished`, not disqualified by `PENALTY_DT` / `PENALTY_SG` / `DID_NOT_PIT`) with at least 1 completed lap and zero scored negative incidents.
3. **Clean blue-flag yields**: `+0.03` per clean yield, capped at `+0.09` (3 yields) per race.

## Losing Safety Rating

Penalties are not scaled down by grid size (except mid-race DNF penalties, which only apply in races with at least 2 human starters):

| Incident                 | `standard` | `relaxed`                       | Notes                                                           |
| ------------------------ | ---------- | ------------------------------- | --------------------------------------------------------------- |
| Contact `< 1.5 m/s`      | `-0.03`    | `0.00`                          | Light rub / door-to-door                                        |
| Contact `1.5`-`5.0 m/s`  | `-0.08`    | `-0.04` (`0.00` if `< 3.5 m/s`) | Moderate bump                                                   |
| Contact `5.0`-`12.0 m/s` | `-0.16`    | `-0.08`                         | Heavy hit                                                       |
| Contact `>= 12.0 m/s`    | `-0.28`    | `-0.14`                         | Severe wreck                                                    |
| Yellow flag caused       | `-0.06`    | `-0.03`                         | `IS_FLG` `Yellow` while racing                                  |
| LFS penalty              | `-0.15`    | `-0.15`                         | DT, SG, 30s, or 45s (e.g. pit speeding, false start, wrong way) |
| Teleport to pits         | `-0.05`    | `-0.05`                         | `IS_PLP` / `TeleportedToPits` while racing                      |
| Clean DNF                | `-0.03`    | `-0.03`                         | `status = dnf` with 0 negative incidents (`>= 2` starters)      |
| Incident-tainted DNF     | `-0.15`    | `-0.15`                         | `status = dnf` after any negative incident (`>= 2` starters)    |
| Object / wall hit        | `0.00`     | `0.00`                          | Logged in `zinc_incident`, ignored for SR due to custom layouts |

### Contact cooldown / chain-reaction merging

LFS's `IS_CON` packet can fire several times in rapid succession during a single door-to-door rub or multi-bounce shunt.

- Repeated contacts between the same `(driver, other)` pair within **`2.5 seconds`** (`CONTACT_MERGE_WINDOW`) are merged into a single contact incident, retaining the **peak `closing_speed`** across the burst.
- Merging happens both live in `Race::record_collision` (so duplicate physics ticks do not inflate `zinc_incident`, collision counts, or live `x`-point notices) and in `compute_race_delta` (as a defense-in-depth pass over recorded incidents).
- If a later tick in the same 2.5s burst has a higher closing speed that crosses into a higher `x`-point tier, only the incremental `x`-point difference is added.

## Live in-race incident feedback and per-race cap

While a race is running (outside `suspended` mode), each scored incident adds `x`-points to the driver's per-race total and sends a private chat notice (`+4x (heavy contact) - race total: 4/17x`):

| Incident                | `standard` | `relaxed`                  |
| ----------------------- | ---------- | -------------------------- |
| Contact `< 1.5 m/s`     | `1x`       | `0x`                       |
| Contact `1.5`-`5.0 m/s` | `2x`       | `1x` (`0x` if `< 3.5 m/s`) |
| Contact `>= 5.0 m/s`    | `4x`       | `2x`                       |
| Yellow flag caused      | `2x`       | `1x`                       |
| LFS penalty             | `4x`       | `4x`                       |
| Teleport to pits        | `1x`       | `1x`                       |

- **Warning**: Crossing `12x` (`18x` in `relaxed`) sends an in-game warning that reaching the cap forfeits race points.
- **Cap enforcement**: Reaching `17x` (`25x` in `relaxed`) sends a cap-reached notice and **forfeits ZINC points** for that race: on `IS_RES`, the `+1` participation point (and therefore any top-3 class/podium bonus) is withheld, and the driver is notified.

## Clean blue-flag yields

1. When LFS raises a blue flag (`IS_FLG` with `flag: Blue, offon: true`) for an active human racer, ZINC records `blue_flag` and opens an `ActiveBlueFlag { car_behind, collided: false }` slot for that `PlayerId`.
2. Any `IS_CON` involving that driver while the blue flag is active sets `collided = true`.
3. When LFS clears the blue flag (`offon: false`), if `collided` is still `false`, ZINC records `blue_flag_yield` and sends a `+SR bonus` chat notice (outside `suspended` mode).

**Known limitation**: `IS_FLG` clearing does not distinguish between `car_behind` completing the pass versus the lapped driver pulling away out of blue-flag range (or `car_behind` pitting/crashing), and there is currently no maximum yield duration check.
