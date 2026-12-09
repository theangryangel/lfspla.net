# Operations

The application ships as two binaries (`lfsplanet` for web/worker/CLI, `lfsplanet-zinc` for the live InSim server) so web releases don't interrupt live racing:

| Role                     | Command                                           |
| ------------------------ | ------------------------------------------------- |
| Web                      | `lfsplanet -c /etc/lfsplanet/config.yaml web`     |
| Worker (HLVC + webhooks) | `lfsplanet -c /etc/lfsplanet/config.yaml worker`  |
| ZINC server              | `zinc -c /etc/lfsplanet/config.yaml`              |
| Migrations               | `lfsplanet -c /etc/lfsplanet/config.yaml migrate` |

Always run `migrate` before starting services on a new release.

## Deployment and releases

Production uses pyinfra, systemd, Caddy, and PostgreSQL (see [deploy/README.md](../deploy/README.md)):

```sh
just deploy-all       # deploy app/frontend/catalogue, then build and deploy ZINC
just deploy           # build release + frontend, deploy app, run migrations, seed catalogue
just deploy-frontend  # build and deploy static frontend only (zero downtime)
just deploy-zinc      # build and deploy the standalone zinc binary only
just deploy-catalogue # deploy catalogue files and artwork only
```

During deploy, Caddy enters maintenance mode, services stop, the binary/frontend update, migrations run, and services restart. If a migration fails, maintenance mode stays on so old code cannot run against a partially migrated schema.

For backups and disaster recovery, see [deploy/runbooks/backups.md](../deploy/runbooks/backups.md).

## Initialising a fresh database

```sh
lfsplanet -c /etc/lfsplanet/config.yaml migrate
lfsplanet -c /etc/lfsplanet/config.yaml vehicles sync-mods
lfsplanet -c /etc/lfsplanet/config.yaml seed /etc/lfsplanet/tracks/*.yaml /etc/lfsplanet/vehicles/*.yaml /etc/lfsplanet/eras/*.yaml
```

## Importing LFSWorld hotlaps

```sh
lfsplanet hotlaps import-lfsworld tmp/s2hotlaps.csv --spr-dir tmp/sprs
```

`--spr-dir` is optional; it recursively matches SPR filenames case-insensitively (including legacy Windows-1252/Latin-1 filenames on Unix) and verifies each SPR header matches the CSV row's username, track, car, and lap time before attaching. Rerunning is safe and resumes attaching missing files.

## Routine maintenance

The daily `lfsplanet-maintenance.timer` runs:

```sh
lfsplanet gc --all --yes
lfsplanet hotlaps rebadge --pending
lfsplanet race-calendar sync
lfsplanet vehicles sync-mods
```

`gc` cleans expired sessions (`--sessions`), stale/revoked PATs (`--access-tokens`, default >90 days), and unreferenced storage objects (`--storage`, default >24h). Use `--dry-run` instead of `--yes` to preview.

## Player restrictions

```sh
lfsplanet players show LFS_USERNAME
lfsplanet players deny uploads LFS_USERNAME   # or allow
lfsplanet players deny auth LFS_USERNAME      # or allow
```

## Recovery commands

```sh
lfsplanet hotlaps fix-eras                    # reclassify laps after era version-rule changes
lfsplanet hotlaps rebadge --era 2007-12-21    # or --open / --all / --pending
lfsplanet hotlaps delete 123                  # delete a lap, restore next PB, rebuild badges
lfsplanet hotlaps verify-sprs era 0.8         # audit stored SPRs (also supports player / hotlap)
lfsplanet hotlaps verify-sprs era 0.8 --delete-invalid
```
