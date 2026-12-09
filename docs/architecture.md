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

The binary (`src/`) owns HTTP routes, CLI commands, config loading, personal access tokens, and community cards. Domain models and workflows live in workspace crates:

Feature crates (`hotlaps`, `zinc`, `race_calendar`) depend on `lfsplanet_core` and never on each other. Shared migrations live in `migrations/` and are embedded by `lfsplanet_core::db::MIGRATOR`.

## Key workflows

- **Catalogue**: YAML files under `assets/` are applied explicitly with `lfsplanet seed` (and `lfsplanet vehicles sync-mods` for Vehicle Mods). PostgreSQL is the source of truth at runtime; startup does not read `assets/`. See [catalogue.md](catalogue.md).
- **Hotlap validation & webhooks**: `lfsplanet worker` polls PostgreSQL with `FOR UPDATE SKIP LOCKED`, validates queued `.spr` uploads in an ephemeral Bubblewrap/Wine sandbox, publishes results/RAFs, and delivers queued Discord webhooks. See [hotlaps/validator.md](hotlaps/validator.md).
- **ZINC**: the standalone `lfsplanet-zinc` binary connects to an LFS server over InSim, rotates seeded combos from PostgreSQL, enforces the licence ladder / handicaps / tyres / safety rating on join, and writes completed races back to PostgreSQL. See [zinc/README.md](zinc/README.md).
- **Maintenance**: A daily systemd timer runs `gc --all --yes`, `hotlaps rebadge --pending`, `race-calendar sync`, and `vehicles sync-mods`. See [operations.md](operations.md).
