# Deployment

pyinfra deploys the Rust API and frontend to a Debian host using PostgreSQL 18,
systemd and Caddy. Requires SSH, sudo, rsync and [uv](https://docs.astral.sh/uv/)
on your workstation. Provisioning installs rsync on the host.

## Configuration

Set these on your workstation. Keep secrets outside Git.

| Variable                         | Value                                                                          |
| -------------------------------- | ------------------------------------------------------------------------------ |
| `LFSPLANET_HOST`                 | SSH host                                                                       |
| `LFSPLANET_SESSION_KEY`          | Saved 128-character hex key; generate once with `openssl rand -hex 64`         |
| `LFSPLANET_OAUTH_CLIENT_ID`      | LFS OAuth client ID                                                            |
| `LFSPLANET_OAUTH_CLIENT_SECRET`  | LFS OAuth secret                                                               |
| `LFSPLANET_ZINC_INSIM_ADDRESS`   | Optional ZINC InSim address (`host:port`)                                      |
| `LFSPLANET_ZINC_ADMIN_PASSWORD`  | Optional ZINC InSim admin password                                             |
| `LFSPLANET_ZINC_REPLAY_BASE_URL` | Optional LFS host replay base URL to mirror `.mpr` files into attachment store |

Set the public domain and redirects in `inventory.py`; defaults are in
`group_data/all.py`. Point DNS at the host and allow ports 80 and 443.

For S3 attachments, see [storage configuration](../docs/attachments.md#configuration).
Leave all four bucket settings unset for local storage. Changing stores requires
[copying existing attachments](../docs/attachments.md#migration-between-stores).

For PostgreSQL backups, set the variables in [backup runbook](runbooks/backups.md) before
provisioning. Use a separate bucket from attachments.

## First deployment

From the repository root:

```sh
uv run --directory deploy --with-requirements requirements.txt pyinfra inventory.py provision.py
```

Provisioning installs packages, creates host paths and prepares pgBackRest
configuration. On a new database, activate backups:

```sh
uv run --directory deploy --with-requirements requirements.txt pyinfra inventory.py pgbackrest.py
```

This briefly restarts PostgreSQL. On a replacement host, [restore first](runbooks/backups.md#restore).

Build and deploy the application and catalogue:

```sh
just deploy
```

## Releases

Run `just deploy` from the repository root. It builds the API and frontend,
deploys both, then runs `catalogue.py` to synchronize Vehicle Mods, seed track
and standard vehicle artwork, badge definitions/artwork, and apply changed era files. Reprovision only for
host or backup configuration changes.

Run `just deploy-all` to deploy the site and catalogue first, then build and
deploy ZINC, installing/enabling `lfsplanet-zinc.service` and restarting it.

Deploy individual parts independently when needed:

- `just deploy-frontend` — static frontend only (zero downtime, no service restarts).
- `just deploy-zinc` — standalone `lfsplanet-zinc` InSim binary and `lfsplanet-zinc.service` only.
- `just deploy-catalogue` — catalogue definitions, artwork, and Vehicle Mods only (pass `--force` / `-f` to re-run era seeding even when era files have not changed).

To replace an existing era, review the change and set `replace_existing_eras = True` in `inventory.py`; reset it afterwards. If era seeding fails after syncing, retry `seed` manually on the host. See [catalogue seeding](../docs/catalogue.md) for input formats and artwork handling.

Frontend releases and catalogue definitions and artwork transfer through rsync
without deleting extra server files. Eras retain file change detection to control
when they are applied. Existing hosts need rsync installed before deploying; rerun
provisioning or install the `rsync` package on the host.

See [operations](../docs/operations.md#deployment-and-releases) for release checks
and failures, and [backups](runbooks/backups.md) for backup checks and recovery.

For the relational badge migration and rebadge sequence, see the
[badge rollout runbook](runbooks/catalogue-badges.md).

## Event imports

Event imports run as a step of the daily `lfsplanet-maintenance.timer`
(`race-calendar sync`), alongside garbage collection, pending badge refreshes and
Vehicle Mod synchronization.
Inspect `journalctl -u lfsplanet-maintenance.service` for import reports and failures.
For an immediate event-only refresh, run `lfsplanet race-calendar sync` with
the deployed configuration.
