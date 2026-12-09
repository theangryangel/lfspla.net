# Catalogue seeding

Catalogue definitions are tagged YAML files under `assets/`. PostgreSQL is the runtime source of truth; startup never reads `assets/`.

```sh
lfsplanet migrate
lfsplanet vehicles sync-mods # syncs Vehicle Mods & covers from LFS.net (needs OAuth)
lfsplanet seed assets/tracks/*.yaml assets/vehicles/*.yaml assets/eras/*.yaml \
  assets/community/*.yaml assets/badges/*.yaml \
  assets/zinc/vehicles.yaml assets/zinc/tracks/*.yaml assets/zinc/combos/*.yaml --dry-run
```

Drop `--dry-run` to commit. All files in a batch are validated before applying in a single transaction. Omitted documents leave stored rows untouched; modifying an existing `Era` requires `--yes`. Artwork paths resolve relative to their YAML file and support SVG, PNG, JPEG, WebP, and AVIF.

Supported `kind` values: `Location`, `Vehicle`, `CommunityCard`, `Badge`, `Era` (see [hotlaps/eras.md](hotlaps/eras.md)), and `ZincVehicles` / `ZincTrack` / `ZincCombo` (see [zinc/README.md](zinc/README.md#catalogue)).

## Locations and tracks

`assets/tracks/*.yaml` (`kind: Location`) defines each location and its nested track configurations:

```yaml
kind: Location
id: BL
name: Blackwood
sequence: 0
# description: ...
# image: ./images/blackwood.webp
tracks:
  - id: BL1
    outline: ./BL1.svg
    # image: ./images/blackwood-gp.webp
```

Track IDs must be valid `insim_core::Track` codes. Move a track to another location YAML to reassign it. Empty locations can be inspected/deleted with:

```sh
lfsplanet track-locations list
lfsplanet track-locations delete OTHER --yes
```

## Standard vehicles

`assets/vehicles/*.yaml` (`kind: Vehicle`) seeds canonical standard vehicles and their images (Vehicle Mods are owned by `vehicles sync-mods`):

```yaml
kind: Vehicle
id: XFG
image: ./XFG.png
```

## Community cards

`assets/community/*.yaml` (`kind: CommunityCard`) populates the homepage **Community & partners** carousel:

```yaml
kind: CommunityCard
id: example-partner
title: Example community project
sequence: 20 # default 0; lower first
enabled: true # default true; set false to unpublish
sponsored: false
theme: purple # neutral (default), cyan, purple, yellow
# starts_at: "2026-11-01T00:00:00Z" # optional RFC 3339 with explicit offset
# ends_at: "2026-12-01T00:00:00Z"
image: ./images/project.webp
content:
  type: partner # partner | image | announcement
  description: A short introduction to the project.
  fit: contain # contain | cover
  link:
    label: Visit the project
    url: https://example.com/ # https://, http://, or site-relative /path
```

Templates:

- `partner`: `description`, `link` (`label`, `url`), optional `image` & `fit` (default `contain`)
- `image`: required `image` & `alt`, optional `description`, `link`, `fit` (default `cover`)
- `announcement`: `body`, optional `link`, `image`, `fit` (default `contain`)

Seeding a card replaces all its fields (omitting an optional field resets it). To withdraw a card, keep the file and seed it with `enabled: false`. Preview templates live in `assets/community/preview/`.

## Badges

`assets/badges/*.yaml` (`kind: Badge`) defines badge presentation independently of eligibility:

```yaml
kind: Badge
id: anniversary
name: Anniversary
description: Took part in our anniversary event
sequence: 100
variants:
  standard:
    image: ./images/anniversary.svg
```

Every badge needs a `standard` variant; ranking badges also need `gold`, `silver`, and `bronze`. Removing a variant that has active awards is rejected. Manual lifetime grants are managed via CLI:

```sh
lfsplanet badges grant anniversary LFS_USERNAME --variant standard --description "Winner"
lfsplanet badges list LFS_USERNAME
lfsplanet badges revoke anniversary LFS_USERNAME
```

## Deployment

`just deploy` deploys the app then runs `deploy/catalogue.py`; `just deploy-catalogue` runs catalogue deployment alone. Replacing existing eras requires temporarily setting `replace_existing_eras = True` in the deploy inventory. See [deploy/README.md](../deploy/README.md).
