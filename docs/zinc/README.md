# ZINC

The standalone `lfsplanet-zinc` binary (`cargo run --bin lfsplanet-zinc -- -c planet.yaml`) connects to an LFS server over InSim, rotates seeded combos from PostgreSQL, enforces the licence ladder (points, handicaps, tyres, and safety rating) on join, and records finished races and incidents.

See [safety-rating.md](safety-rating.md) for the Safety Rating rules and incident cap.

## Configuration

Optional `zinc` section in `planet.yaml` (read only by `lfsplanet-zinc`):

```yaml
zinc:
  server_id: default # stable identity for this server's active event
  insim_address: 127.0.0.1:29999 # start InSim in LFS with /insim 29999
  admin_password: hunter2 # optional; needed for track changes
  restart_after_seconds: 120
  practice_seconds: 30 # before the first race per combo; 0 disables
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

## Events and Idle

Event occurrences live in `zinc_event`, independently of Zinc race results.
Each has a generated numeric ID, server identity, title/description, format configuration,
a required advertised start time and optional end time, and a lifecycle status. Scheduled times
are informational: administrators explicitly start and stop events. A partial
unique index allows at most one active event per server. There are no database
CHECK constraints restricting event kinds or statuses.

The initial executable format is `idle`: a spectator lobby with a persistent
"ZINC is taking a breather" notice. Shortcut and precision are reserved
format names; their playable services and bonus points are future work. Typed
result storage, public results tables and demo standings are available now.
Unsupported formats are rejected before an admin command changes the active
selection. Idle's configuration is an empty JSON object.

After applying migrations (`lfsplanet migrate`) and restarting the Zinc binary,
an administrator can exercise the switcher entirely in game:

```text
!event idle
!event status
!event stop
!event start 123
```

`idle` creates and starts a new Idle occurrence, reporting its number. `start <id>`
starts an existing scheduled or paused event. Stop the current event before
starting a different one. `stop` marks the event paused and returns to normal
Zinc; it does not finalise results or award points. `status` reports the running
mode or an error applying the saved selection. These admin commands remain
available in Idle.

The active selection survives process, InSim and LFS restarts. Startup loads
only the selected mode, so Idle does not require a seeded Zinc catalogue.
Changes made through the event service API are also reconciled every two
seconds. Edit an active event's configuration while paused; it is loaded when
the event next starts.

Switching stops Zinc's director, rules/UI, announcer and vote policy. Idle ends
the current session and rejects track joins with an explanation. No Zinc
scoring runs during Idle; when leaving Zinc, its existing stop handler flushes
any race results already collected. Returning to Zinc constructs fresh services
and reloads player progression from PostgreSQL; live shuffle state, dialogs
and the temporary XP multiplier reset. Mode preparation failures leave the
current services running and are retried. An installation failure after teardown
exits for the process supervisor to restart using the persisted selection.

Keep `server_id` stable across restarts and unique for each LFS server sharing
the database. Run one Zinc process per LFS server. InSim disconnection exits with
an error so the existing systemd `Restart=on-failure` policy reconnects; a
requested shutdown still exits normally.

## Event pages and public API

`/zinc/events` lists upcoming/active events and the archive, with format filters
and pagination. `/zinc/events/{id}` shows the event's advertised schedule,
plain-text information/rules and session information. Active events have
a join link when configured. The Zinc overview showcases the first three
upcoming/active events. Times are displayed in the visitor's local timezone.

The read-only endpoints are:

- `GET /api/v1/zinc/events`: paginated events, with `view=upcoming|past|all`
  (default `upcoming`) and an optional `kind=idle|shortcut|precision`.
- `GET /api/v1/zinc/events/{id}`: event details and the configured join URL.
- `GET /api/v1/zinc/events/{id}/results`: paginated format-ranked results.

Both endpoints are scoped to the configured `zinc.server_id`. Upcoming means
scheduled, active or paused; the archive contains awaiting-results, completed
and cancelled events. Lifecycle status determines these groups, independently
of advertised dates. Active events sort first; schedules sort oldest first and
the archive newest first. Format configuration is
not part of the public response. Event administration remains in game or through
the existing service API.

The debug-only demo command adds seven sample event occurrences for the
configured server alongside the existing demo players and races. To add only
event examples, run:

```sh
cargo run --locked -- demo --yes --zinc-events-only
```

Examples cover all three formats, advertised schedules, paused
sessions and the archive. Their dates are relative to the first insertion.
Stable IDs prevent duplicates on reruns; existing edits and lifecycle states
are preserved. Demo generation does not activate an event or change the
server's selected mode. The example Idle occurrence can be started manually
to exercise the active-event page.

## Event results

`zinc_event_result` stores one row per event/player: typed JSONB data and an
update time. There is no stored position. `event.results(database, limit, offset)`
returns an `EventResults` enum (`Idle`, `Shortcut`, or `Precision`).
SQL ranks all entrants before pagination using the event format:

- Shortcut: fastest valid time.
- Precision: smallest absolute difference between actual and target time.
- Idle: no results.

`RANK()` preserves tied performances (`1, 1, 3`), with player ID providing stable
row order within a tie. `services::event_results::record` upserts one player's
current result; improvements do not rewrite other drivers. The service validates
that payloads match the format. `finalise` requires a paused or awaiting-results
event and marks it completed; subsequent writes through the service are rejected.
Neither operation records a Zinc race, changes Safety Rating or awards points.

The event page shows format-specific columns and marks standings provisional
until completion. `demo --yes --zinc-events-only` also adds sample results for
existing demo drivers, preserving existing results. Run ordinary demo generation
first if the database has no demo players. Playable services will use the same
recording interface; individual attempt history and bonus awards remain separate
future work.

## In-game commands

- `!cars` / `!track`, `!rank` / `!stats`, `!top`, `!help`
- `!motd`: reopen the configured welcome message
- `!rotate` / `!rotate <id>` (admin): move to the next combo immediately, or jump to a specific combo by id/slug
- `!xp` / `!xp rate <1-255>` (admin): inspect or set the XP multiplier for races starting from now (scales finish and podium bonuses, leaves SR unchanged, resets to `1x` on restart)

## In-game prompts

Each combo begins with practice before its first race, controlled by
`zinc.practice_seconds` (default `30`; `0` disables practice). During
practice the prompt block shows a live countdown to the race start.
Restart and qualifying votes are blocked for players; host actions (UCID 0)
are allowed so the director can restart from practice into racing.

There is no permanent topbar. Temporary prompts stack upward at the lower left,
inset 40 units from the left and 55 from the bottom, above the lobby's Leave
button and clocks, within a quarter of the screen width. A light-grey backing
with white text keeps prompts readable; track-change notices are yellow and
voting retains dark buttons.
Restart/track-change countdowns sit at the bottom, with round voting above them.
A passive pit reminder appears while a racing entrant still needs a stop and
clears after a completed stop. Long destination names wrap onto additional lines.
Points, safety rating and the next points unlock are available in `!rank` / `!stats`;
vehicle requirements remain in `!cars`.

Use `!uidebug` to toggle a private static preview of the prompt stack in the lobby
or on track. It shows sample voting, pit and track-change prompts. Clicking either
sample vote closes the preview without recording a vote. Real prompts return when
the preview closes; preview state is cleared on disconnect.

## In-game dialogs

The clickable `!help` guide, welcome message, vehicle guide, rank/stats and
leaderboard share Zinc's
single-background dialog shell, with transparent text, consistent padding and
light clickable controls. Panels are centred, use widths suited to their content,
and grow vertically as text wraps. Cars and standings use aligned table columns;
rank/stats use labels and values, with an unlocked-class browser. Select a class to view its
vehicles and setup restrictions, then Back to return to your stats. Both levels
paginate so fully unlocked licences fit on screen. Only vehicle access status uses red/green text.

`!help` toggles the command guide. Select a command to run it; opening another
dialog replaces Help. Admin actions are shown only to admins and permissions
are checked again when clicked. Commands with arguments show their chat syntax.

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

Every event requires a scheduled start. Existing undated events are migrated
using their creation time (bounded by an earlier scheduled end, if present).
The public table has Start and Finish columns using standard local date/time
formatting. Event names have a muted numeric ID and a small Upcoming, Now,
Completed or Cancelled tag. Internal lifecycle states such as paused are not
displayed as tags.
