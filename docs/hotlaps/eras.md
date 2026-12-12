# Eras and rankings

An era defines an LFS version range, an LFS installation, and one or more rankings. A track/vehicle pair is eligible in an era only if at least one ranking selects it.

Definitions live as `kind: Era` YAML files under `assets/eras/`, applied to PostgreSQL with `lfsplanet seed`:

```sh
lfsplanet seed assets/eras/*.yaml --dry-run
lfsplanet seed assets/eras/*.yaml
lfsplanet hotlaps era list
lfsplanet hotlaps era export 2007-12-21 > era.yaml
lfsplanet seed era.yaml --yes # --yes required when modifying an existing era
lfsplanet hotlaps era open 2007-12-21
lfsplanet hotlaps era close 2007-12-21
lfsplanet hotlaps era delete 2007-12-21 --yes
```

Omitted eras are left untouched. Modifying an existing era requires `--yes` and may delete laps that fall outside its updated combinations (shown in the change summary). Referenced installations, tracks, and vehicles must already exist (or be seeded in the same batch).

## Disciplines

Rankings default to `discipline: circuit` and also support `discipline: drag`. Discipline is for navigation and API filtering (`?discipline=circuit|drag`); it does not change chart identity or scoring.

## Completion badges

A ranking can award a completion badge alongside its ranked badge:

```yaml
badge:
  id: nutter
  qualification:
    type: ranked
    limit: 3
  completion:
    id: gabor
```

Every driver with a published lap on every chart in that ranking earns the completion badge regardless of position. Badge IDs reference [catalogue badges](../catalogue.md#badges) and must be seeded first.

## Era statistics cache

`GET /api/v1/eras/{era}/stats` is cached in memory for one hour per era; restarting `web` clears the cache.

The overview and All laps pages offer **Submission date** under **Add filter**.
Choose a UTC date range or a preset. The selected range is stored in the page
URL and can be combined with the other lap filters.

`GET /api/v1/hotlaps` accepts `submitted_from` (inclusive) and
`submitted_before` (exclusive), as RFC 3339 timestamps. These filters also
apply to pagination totals.
