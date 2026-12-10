# ZINC

The standalone `lfsplanet-zinc` binary (`cargo run --bin lfsplanet-zinc -- -c planet.yaml`) connects to an LFS server over InSim, rotates seeded combos from PostgreSQL, enforces the licence ladder (points, handicaps, tyres, and safety rating) on join, and records finished races and incidents.

See [safety-rating.md](safety-rating.md) for the Safety Rating rules and incident cap.

## Configuration

Optional `zinc` section in `planet.yaml` (read only by `lfsplanet-zinc`):

```yaml
zinc:
  insim_address: 127.0.0.1:29999 # start InSim in LFS with /insim 29999
  admin_password: hunter2 # optional; needed for track changes
  restart_after_seconds: 120
  join_url: "lfs://join=..." # optional website join link
  announcer: # set null or messages: [] to disable
    interval_seconds: 300
    messages:
      - "^7Visit ^3lfspla.net ^7- type ^3!cars ^7for this venue's cars and setup requirements."
  motd: # optional
    title: ZINC Is Not CTRA
    lines:
      - A tribute to clean community racing.
      - Type ^3!help^7 for commands.
    button: LET'S RACE # defaults to CLOSE
```

Announcer messages rotate one per interval while players are connected and must each fit a single 127-byte LFS chat line.

## Catalogue

The licence ladder, circuits, and combos live in PostgreSQL and are seeded from `assets/zinc/` via `lfsplanet seed`:

```sh
lfsplanet seed assets/zinc/vehicles.yaml assets/zinc/tracks/*.yaml assets/zinc/combos/*.yaml
```

- **`ZincVehicles`** (`assets/zinc/vehicles.yaml`): licence ladder grouped into `classes`, each with `vehicles` (`vehicle`, optional `id`/`name`, `points_required`, `h_mass`, `h_tres`, optional `tyres`, optional `min_safety_rating`).
  - `tyres` uses InSim compound names: `R1`, `R2`, `R3`, `R4`, `RoadSuper`, `RoadNormal`, `Hybrid`, `Knobbly`. Empty/omitted allows any compound; every wheel must use a permitted compound (mixing and pit swaps allowed).
- **`ZincTrack`** (`assets/zinc/tracks/*.yaml`): circuit definition (`track`, optional `id`/`name`/`layout`/`author`, `times`, `safety`: `standard` | `relaxed` | `suspended`).
- **`ZincCombo`** (`assets/zinc/combos/*.yaml`): rotation entry (`track`, `length`: `{ laps: n }` or `{ hours: n }`, `vehicles`/`classes`, optional `times`/`safety`/`min_safety_rating`, `start`, `must_pit`, `wind`, `races`, `enabled`, `weight`: float `>= 0.0`, default `1.0`; `0` excludes from automatic rotation while keeping `!rotate <id>` usable).

Combo changes take effect on the next rotation without restarting ZINC; ladder changes require a restart.

## In-game commands

- `!cars` / `!track`, `!rank` / `!stats`, `!top`, `!help`
- `!motd`: reopen the configured welcome message
- `!rotate` / `!rotate <id>` (admin): move to the next combo immediately, or jump to a specific combo by id/slug
- `!xp` / `!xp rate <1-255>` (admin): inspect or set the XP multiplier for races starting from now (scales finish and podium bonuses, leaves SR unchanged, resets to `1x` on restart)

## In-game dialogs

The welcome message, vehicle guide, rank/stats and leaderboard share Zinc's
single-background dialog shell, with transparent text, consistent padding and
light clickable controls. Panels are centred, use widths suited to their content,
and grow vertically as text wraps. Cars and standings use aligned table columns;
rank/stats use labels and values, with an unlocked-class browser. Select a class to view its
vehicles and setup restrictions, then Back to return to your stats. Both levels
paginate so fully unlocked licences fit on screen. Only vehicle access status uses red/green text.

Each player has one dialog slot. Opening a dialog replaces the one already open.
The vehicle guide opens automatically once per combo when the lobby is ready.
An automatically opened guide closes when the session starts.
Use `!cars` or `!track` to open it at any time. The class list shows how many
variants you can race and how many other connected drivers can race each class,
including on loaners. Select a class to view its vehicle
table; Back restores the previous class-list page. Both levels paginate.
The table lists each variant's minimum setup, permitted tyres, points/SR
requirements (including points still needed), and availability. Available variants
remain first. The welcome message wraps configured paragraphs automatically and
paginates long messages; existing MOTD settings and LFS colour codes still work.
