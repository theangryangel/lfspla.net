# Replay validation

`lfsplanet worker` runs HLVC replay validation jobs from PostgreSQL.

## Configuration

```yaml
worker:
  poll_interval_seconds: 2

hotlaps:
  allow_uploads: true # set false to return 503 uploads_paused on new uploads
  allow_test_validation: false # dev only; must stay false in production
  installation_root: /srv/lfs
  runtime:
    wine_prefix: /srv/lfs/.wine
    wine_executable: /usr/bin/wine
    bubblewrap_executable: /usr/bin/bwrap
  validation:
    timeout_seconds: 300
```

## Host requirements (Linux)

- Wine
- Bubblewrap >= 0.11.0 (not setuid) with unprivileged user namespaces enabled
- Persistent `hotlaps.installation_root` and Wine prefix parent directory

## Managing LFS installations

```sh
lfsplanet hotlaps installation add 0.8 \
  --download-url 'https://www.lfs.net/file_lfs.php?name=LFS_S3_8C20_setup.exe' \
  --username YOUR_USERNAME \
  --unlock-code "$LFS_UNLOCK_CODE"

lfsplanet hotlaps installation update 0.8
lfsplanet hotlaps installation path 0.8

# Optional: trim large unused files after install/update
lfsplanet hotlaps installation trim 0.7 --dds --yes
lfsplanet hotlaps installation trim 0.8 --dds --lgh --yes

# Test one local replay directly through the HLVC sandbox
lfsplanet hotlaps validate 0.8 /path/to/replay.spr
```

Installers are cached under `installation_root/.cache/installers` (delete a cached file to force a fresh download). Existing installations are never overwritten.

## How HLVC validation works

- Workers claim `hotlap.validate` jobs from the `job` table with `FOR UPDATE SKIP LOCKED` and run LFS HLVC inside an ephemeral Bubblewrap overlay. Only `mods/` and `cache/` persist across runs so downloaded Vehicle Mods stay cached.
- Infrastructure failures retry with exponential backoff (up to 5 attempts); invalid HLVC verdicts are final (e.g. `8`/`23` false start, `13` replay ended before best lap finished).
