# Configuration

Default config path is `planet.yaml` (override with `-c` / `--config`). Generate a starter config with:

```sh
lfsplanet generate-config --development > planet.yaml
# or --production (enables secure cookies, disables force-validate)
```

Sections map to their owning crates: `database`, `storage`, `lfs_net`, `web`, `hotlaps`, and `zinc` (optional). Relative paths resolve against the config file's directory.

- For `hotlaps` configuration, see [hotlaps/validator.md](hotlaps/validator.md#configuration).
- For `zinc` configuration, see [zinc/README.md](zinc/README.md#configuration).

## Object storage

`storage.object_store_root` accepts a local path (`data/storage`, `file://...`) or an S3 URL (`s3://bucket/prefix`).

For S3, configure credentials via standard `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and (for S3-compatible hosts) `AWS_ENDPOINT` environment variables. Web, worker, and maintenance processes must share the same store and environment. See [attachments.md](attachments.md) for cutover and GC details.

## LFS.net

```yaml
lfs_net:
  outbound_http_timeout_seconds: 15
  oauth:
    client_id: ...
    client_secret: ...
```

## Site notice

`web.site_notice` renders an optional plain-text banner across the site. Omit or leave blank to hide it. Restart `web` after changing config; open browser tabs pick up notice and upload-pause changes automatically on `/api/v1/me` refresh.
