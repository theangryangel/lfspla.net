# Development quick start

Prerequisites: stable Rust, Node.js 24+, Docker Compose, `just`, and `tmux`.

## Quick start (with demo data)

No LFS API credentials or local LFS install needed:

```sh
just setup
just demo
just dev
```

Open <http://localhost:5173/hotlaps/demo>. `just demo` inserts built-in tracks/vehicles and creates a closed **Demo** era with synthetic players, hotlaps, and ZINC races (debug builds only). Pass `--seed <n>` via `cargo run -- demo --yes --seed 123` to repeat a run.

Demo generation also adds sample Zinc events for `/zinc/events`, including
upcoming sessions and an archive. To add only events to an existing development
database, run `cargo run -- demo --yes --zinc-events-only`. Repeated runs preserve
existing events and never change the active server mode.

## Full setup (with LFS sign-in & mod sync)

1. Run `just setup` (checks deps, starts PostgreSQL, runs migrations, creates `planet.yaml` if missing).
2. [Register an LFS API app](https://www.lfs.net/account/api):
   - Callback URL: `http://localhost:5173/auth/lfs/callback`
   - Turn off **Single page app**
   - Replace both `REPLACE_ME` values in `planet.yaml` with your client ID and secret.
3. Run `just seed` to sync vehicles/mods and seed the catalogue.
4. Run `just dev` (or `just dev --watch` if you have `bacon` installed) and open <http://localhost:5173>.

## Common tasks

- **Stop everything**: `just stop` (kills the `lfs-planet` tmux session and stops PostgreSQL). Detach tmux with `Ctrl-b d`.
- **Reset database**: `docker compose down --volumes && just migrate`.
- **Test hotlap uploads without HLVC**: enable **Force validate** under **Account > Hotlaps** (enabled by default in dev `planet.yaml`). For real replay validation, see [hotlaps/validator.md](hotlaps/validator.md).
- **Regenerate TypeScript SDK** (after API route/schema changes, requires Docker): `just generate-sdks` and commit the result.
- **Generate track outlines**: `just track-gen ~/LFS/data/pth/*.pth`.

See [configuration.md](configuration.md) for config options and [CONTRIBUTING.md](../CONTRIBUTING.md) for repo checks.

## Troubleshooting

- **Port in use**: free `5173`, `8000`, or `5432`.
- **Login fails**: verify OAuth credentials and callback URL in `planet.yaml`.
- **Frontend deps changed**: run `just stop` then `just dev`.
