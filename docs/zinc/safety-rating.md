# ZINC Safety Rating

ZINC tracks an iRacing-inspired **Safety Rating (SR)** alongside ZINC points.

- **Scale**: `0.00`–`4.99` (stored as hundredths `0..=499`), starting at `2.50` (`250`).
- **Persistence**: Each `zinc_round_entry` stores `safety_delta` (clamped to `-1.00..=+0.50` per race) and clamped `safety_after` (`0..=499`).

## Safety modes

Configured on `ZincTrack` (default `standard`) and optionally overridden on `ZincCombo`:

| Mode        | Effect                                                                                                    |
| ----------- | --------------------------------------------------------------------------------------------------------- |
| `standard`  | Full SR gains/penalties; `17x` incident cap (`12x` warning)                                               |
| `relaxed`   | Light contact (`< 3.5 m/s`) ignored; heavier contact & yellow penalties halved; `25x` cap (`18x` warning) |
| `suspended` | Incidents logged, but `safety_delta` is `0.00` and no live `x`-point warnings or cap apply                |

## Minimum SR gating

`ZincVehicle` and `ZincCombo` accept an optional `min_safety_rating` (`0.00`–`4.99`). Both must be met on join (alongside points, handicaps, and tyres), even in `suspended` mode. Earned points are never lost if SR drops; recovering SR restores access.

## Earning SR

Positive gains scale by human starters. Solo races offer a reduced recovery route, while populated multiplayer races reward clean driving more:

| Human starters | Multiplier |
| -------------- | ---------- |
| `1`            | `0.25x`    |
| `2`            | `0.50x`    |
| `3`–`4`        | `0.75x`    |
| `5`–`8`        | `1.00x`    |
| `9+`           | `1.25x`    |

Pre-multiplier gains:

1. **Clean driving time**: `+0.04` per clean driving minute (capped at `+0.30`), weighted by `clean_laps / laps_done`. Uses `race_time`, falling back to `best_lap * laps_done`, then `60s * laps_done`.
2. **Clean finish**: `+0.12` for finishing (`>= 1` lap, no disqualifying flags, zero scored negative incidents).
3. **Clean blue-flag yields**: `+0.03` per yield without contact while under a blue flag (capped at `+0.09`).

For example, five clean minutes plus a clean finish earns `+0.32` SR with 5–8 human starters, or `+0.08` solo. Credit remains time-weighted, so short ovals do not earn faster than longer circuits for the same clean driving time. SR is applied when the race is recorded; suspended races still earn nothing.

## Losing SR & live incident cap

Penalties are not scaled by grid size (DNF penalties apply only with `>= 2` human starters). Repeated `IS_CON` contacts between the same car pair within **2.5s** merge into a single incident keeping the peak closing speed.

| Incident                     | `standard` SR / `x` | `relaxed` SR / `x`                  |
| ---------------------------- | ------------------- | ----------------------------------- |
| Contact `< 1.5 m/s`          | `-0.03` / `1x`      | `0.00` / `0x`                       |
| Contact `1.5`–`5.0 m/s`      | `-0.08` / `2x`      | `-0.04` / `1x` (`0` if `< 3.5 m/s`) |
| Contact `5.0`–`12.0 m/s`     | `-0.16` / `4x`      | `-0.08` / `2x`                      |
| Contact `>= 12.0 m/s`        | `-0.28` / `4x`      | `-0.14` / `2x`                      |
| Yellow flag                  | `-0.06` / `2x`      | `-0.03` / `1x`                      |
| LFS penalty (DT/SG/30s/45s)  | `-0.15` / `4x`      | `-0.15` / `4x`                      |
| Teleport to pits             | `-0.05` / `1x`      | `-0.05` / `1x`                      |
| Clean / incident-tainted DNF | `-0.03` / `-0.15`   | `-0.03` / `-0.15`                   |
| Object / wall hit            | `0.00` / `0x`       | `0.00` / `0x`                       |

Reaching the race incident cap (`17x` standard / `25x` relaxed) forfeits ZINC finish and podium points for that race.
