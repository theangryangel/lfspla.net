# Configuration

The config file is `planet.yaml`. Use `--config PATH` (or `-c`) to change it.
For local development:

```sh
just setup
```

This uses database host `localhost`, public URL `http://localhost:5173`, HTTP
cookies, and enables Force validate. Existing files are never overwritten.
Replace the generated `REPLACE_ME` OAuth values with credentials from
[developer setup](development.md).

The task selects `--development`. The CLI requires `--production` or
`--no-production` (also called `--development`); they cannot be combined.
Production mode enables secure cookies and disables Force validate.
Set its public URL and database URL before use.

Deployment uses HTTPS and secure cookies.

Sections follow the crates that own them: `database` and `storage` (core), `lfs_net`
(`lfsplanet_lfs_net_api`), `web` (the binary), `hotlaps` and `zinc`.

`hotlaps.validation.poll_interval_seconds` and `hotlaps.validation.timeout_seconds`
control hotlap validation. `hotlaps.webhooks.workers` sets concurrent deliveries per
worker process and defaults to 3. Deliveries to the same destination are
serialized. Keep the count within the worker's database connection limit. The
deployment inventory sets it with `webhook_workers` in
`deploy/group_data/all.py`.

## Object storage

`storage.object_store_root` accepts a filesystem path or an object-store URL.
The existing local configuration remains valid:

```yaml
storage:
  object_store_root: data/storage
```

Relative filesystem paths resolve against the configuration file's directory.
The directory is created when the store is opened. Absolute paths and local
`file://` URLs are also supported.

S3 support is enabled by default. Compile with `cargo build --release` and configure:

```yaml
storage:
  object_store_root: s3://my-bucket/lfsplanet
```

The URL selects the bucket and prefix. Attachment keys remain relative to
that prefix, including during listing and garbage collection. Configure the
backend through environment variables such as `AWS_REGION`,
`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and `AWS_SESSION_TOKEN` when needed.
S3-compatible services can also supply `AWS_ENDPOINT`. The bucket must already
exist. Web, worker and maintenance processes must use the same location and
backend environment.

Other supported remote backends require their corresponding Cargo feature
(`azure`, `gcp`, or `http`). An unavailable backend fails when the store is
constructed. Changing the location does not migrate existing objects; copy them
to the new location while preserving their relative keys. See the
[attachment storage cutover guide](attachments.md) for the deployment procedure.

## lfs.net

`lfs_net` configures how the application reaches lfs.net: the API client used for
OAuth login and Vehicle Mod synchronisation, and the HTTP timeout that also bounds
installer downloads. Rename an existing `lfs` section to `lfs_net`; the old key is
rejected.

```yaml
lfs_net:
  outbound_http_timeout_seconds: 15
  oauth:
    client_id: …
    client_secret: …
```

## Local LFS installations

Installations, the platform runtime, validation and webhook delivery are hotlap
settings:

```yaml
hotlaps:
  installation_root: /srv/lfs
  runtime:
    wine_prefix: /srv/lfs/.wine
    wine_executable: /usr/bin/wine
    bubblewrap_executable: /usr/bin/bwrap
  validation:
    poll_interval_seconds: 2
    timeout_seconds: 300
  webhooks:
    workers: 3
```

To upgrade an existing file:

- Rename the `lfs` section to `lfs_net`, keeping `oauth` and
  `outbound_http_timeout_seconds`.
- Move `lfs.installation_root` to `hotlaps.installation_root`.
- Move `lfs.wine_prefix`, `lfs.wine_executable` and `lfs.bubblewrap_executable`
  into `hotlaps.runtime`.
- Move `worker.hlvc` to `hotlaps.validation` and `worker.webhooks` to
  `hotlaps.webhooks`, then remove `worker`.

The old keys are rejected. Installers are cached automatically under
`installation_root/.cache/installers`. Relative installation and Wine prefix paths
resolve against the configuration file's directory; executable paths are used as
given.

Linux uses Wine and Bubblewrap for installation, updates and replay validation, and
rejects unknown fields in `hotlaps.runtime`. Other platforms ignore unrecognized
fields in `hotlaps.runtime` and return an unsupported error for those operations.
Every other section rejects unknown fields on every platform. Installation trimming
uses portable filesystem code. The unsupported implementation is also compiled and
tested on Linux.

## Site notice and upload pause

```yaml
web:
  site_notice: "This is a test site; data may be deleted."
hotlaps:
  allow_uploads: true
```

`web.site_notice` is optional; omit it, set it to null, or use an empty string
to hide the banner. The notice is rendered as plain text.
`hotlaps.allow_uploads` defaults to true. Set it to false to reject new API
uploads with HTTP 503 (`uploads_paused`) while keeping browsing and existing
validation jobs available. Per-account and per-era restrictions still apply.

Restart the web process after changing configuration. Open frontend tabs refresh
`/api/v1/me` every five minutes while visible, and when the tab becomes visible.
The refresh updates the banner and upload controls without reloading the page;
the API enforces the pause even before a tab refreshes.

## ZINC

`lfsplanet zinc run` connects to an LFS server over InSim and runs the ZINC
rotation, points and licences there. The `zinc` section is optional, and only
that command reads it; within it, `licences` and `combos` are required. Before
connecting, it checks that every track and vehicle named here is in the
catalogue (mods need `lfsplanet vehicles sync` first), and loads every driver's
points so far. Rounds, results, points and incidents are written to the
database as they happen.

```yaml
zinc:
  insim_address: 127.0.0.1:29999 # start InSim in LFS with /insim 29999
  admin_password: hunter2 # optional; the director needs it to change track
  restart_after_seconds: 60 # after the winner finishes
  motd: # optional
    title: ZINC Is Not CTRA
    lines:
      - A tribute to clean community racing.
      - Type ^3!help^7 for commands.
    button: LET'S RACE # CLOSE if left out
  # Rung n needs n points, and rungs stack. The first is every driver's start.
  licences:
    - [UF1, XFG]
    - [1DFF72]
    - [XFR]
    - [XRG]
    - [XRT, RB4, FXO]
    - [LX4]
  # Reshuffled each pass.
  combos:
    - name: Park Life Circuit
      track: SO6X
      layout: Park Life Circuit V1 # loaded with /axload
      length: { laps: 3 }
      vehicles: [UF1, XFG, 1DFF72, XFR, XRG, XRT, RB4, FXO, LX4]
      times: [{ set: { at: "12:00" } }]
    - name: Fern Bay Club
      track: FE1
      length: { laps: 3 }
      must_pit: true
      start: reverse
      vehicles: [UF1, XFG, 1DFF72]
      times:
        - set: { at: "00:00" }
        - set: { at: "12:00" }
        - set: { at: "17:00", date: 21 Mar, speed: 60 } # into the night
    - name: Aston Cadet
      track: AS1
      length: { laps: 3 }
      start: random
      vehicles: [UF1, XFG, 1DFF72, XFR, XRG, XRT, RB4, FXO, LX4]
      times: [live]
    - name: Kyoto Mini Oval
      track: KY1X
      layout: Mini Oval
      length: { laps: 5 }
      vehicles: [UF1]
      times: [{ set: { at: "12:00" } }]
    - name: Blackwood GP
      track: BL1
      length: { laps: 3 }
      vehicles: [UF1, XFG, 1DFF72, XFR, XRG, XRT, RB4, FXO, LX4]
      times: [{ set: { at: "06:00" } }]
    - name: Blackwood Rallycross
      track: BL3
      length: { laps: 3 }
      start: random
      vehicles: [UF1, 1DFF72]
      times: [{ set: { at: "12:00" } }]
```

Each combo takes:

- `track` and `length`. `length` is `untimed`, `practice`, `{ laps: n }` or
  `{ hours: n }`; LFS runs 1 to 99 laps, tens of laps up to 1000, or 1 to 48
  hours.
- `name`, shown in place of the track code.
- `layout`, a layout saved on the server.
- `vehicles`. Empty allows every car, mods included; licences narrow it per
  driver.
- `times`, one picked at random each visit. Each is `live` or `set` with
  `at` (`HH:MM`), `date` (`21 Mar`), `utc` (hours) and `speed` (0, the default,
  stops the clock). Empty leaves the server's clock alone.
- `start` (`fixed`, `finish` (the default), `reverse` or `random`),
  `must_pit`, `wind` (0 for none) and `races` before the next combo (1 by
  default).
