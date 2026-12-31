# Architecture

lfspla.net is a Rust API, worker, and InSim service backed by PostgreSQL and object storage, with a Svelte frontend (`frontend2`).

```mermaid
flowchart LR
    User[Browser\nor API client] --> Caddy[Caddy]
    Caddy --> Frontend[Svelte frontend]
    Caddy --> Web[web]

    subgraph App["Rust binaries"]
        Web[lfsplanet web]
        Worker[lfsplanet worker]
        Commands[lfsplanet migrate / seed / gc]
        Zinc[zinc]
    end

    App --> Database[(PostgreSQL)]
    App --> Storage[Object storage]
    Worker --> Game[LFS HLVC\nBubblewrap + Wine]
    Zinc --> LFS[LFS server\nInSim]
```

## Workspace layout

The workspace splits into three tiers plus two deployed binaries:

- **Leaf libraries (`crates/`)**: self-contained parsers, clients, and infrastructure with zero internal `lfsplanet_*` dependencies (`lfsplanet_game_version_req`, `lfsplanet_jobs`, `lfsplanet_lfs_installations`, `lfsplanet_lfs_net_api`, `lfsplanet_lfs_net_leagues`, `lfsplanet_pubstat`, `lfsplanet_spr`, plus the standalone `lfsplanet_track_gen` SVG tool).
- **Domain crates (`crates/`)**: `lfsplanet_core` owns shared SeaORM entities, catalogue primitives, storage, and database setup (`MIGRATOR` embeds `migrations/`). Vertical feature crates (`lfsplanet_hotlaps`, `lfsplanet_zinc`, `lfsplanet_race_calendar`) depend on `lfsplanet_core` and leaf crates, never on each other, and keep no Axum/HTTP dependencies. Each follows a consistent `models/`, `services/`, and `settings/` layout.
- **Deployed binaries**:
  - `lfsplanet` (`src/`): single web, background worker, and CLI binary. `src/web/` owns the Axum router, middleware, OpenAPI document, `/api/v1` endpoints, and `/api/pubstat` compatibility routes; `src/worker.rs` registers domain job processors with `lfsplanet_jobs`; `src/cli/` owns operator and maintenance commands; `src/catalogue.rs` composes catalogue YAML kinds across crates.
  - `lfsplanet-zinc` (`crates/lfsplanet_zinc_insim`): standalone InSim server binary deployed independently so web updates never interrupt live races.

## Key workflows

- **Catalogue**: YAML files under `assets/` are applied explicitly with `lfsplanet seed` (and `lfsplanet vehicles sync-mods` for Vehicle Mods). PostgreSQL is the source of truth at runtime; startup does not read `assets/`. See [catalogue.md](catalogue.md).
- **Hotlap validation**: `lfsplanet worker` polls PostgreSQL with `FOR UPDATE SKIP LOCKED`, validates queued `.spr` uploads in an ephemeral Bubblewrap/Wine sandbox, and publishes results/RAFs. See [hotlaps/validator.md](hotlaps/validator.md).
- **ZINC**: the standalone `lfsplanet-zinc` binary connects to an LFS server over InSim, rotates seeded combos from PostgreSQL, enforces the licence ladder / handicaps / tyres / safety rating on join, and writes completed races back to PostgreSQL. See [zinc/README.md](zinc/README.md).
- **Maintenance**: A daily systemd timer runs `gc --all --yes`, `race-calendar sync`, and `vehicles sync-mods`. See [operations.md](operations.md).
