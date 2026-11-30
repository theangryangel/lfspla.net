# Catalogue seeding

Catalogue definitions are versioned YAML documents under `assets/tracks/`,
`assets/vehicles/`, `assets/eras/`, `assets/community/`, and `assets/badges/`. PostgreSQL is the source of truth at
runtime; startup does not apply these files.

## Applying definitions

```sh
lfsplanet migrate
lfsplanet seed assets/tracks/*.yaml assets/vehicles/*.yaml assets/eras/*.yaml assets/community/*.yaml assets/badges/*.yaml --dry-run
lfsplanet seed assets/tracks/*.yaml assets/vehicles/*.yaml assets/eras/*.yaml assets/community/*.yaml assets/badges/*.yaml
```

`seed` accepts one or more explicit YAML file paths, including shell-expanded
globs. Each document requires `kind: Location`, `kind: Vehicle`, `kind: Era`, `kind: CommunityCard`, or `kind: Badge`.
Untagged YAML and stdin are rejected. All supplied files are parsed and validated
before application, and database changes are applied in one transaction.

Omitted definitions leave stored data untouched. Changing an existing era
requires `--yes` and may remove laps outside its new combinations; see
[eras and rankings](eras.md) for policy and management commands. New eras need
no confirmation.

`--dry-run` validates proposed rows inside a transaction and rolls it back,
without uploading artwork or rebuilding personal bests or badges. PostgreSQL
sequences may advance. A configured, migrated database is required. Referenced
LFS installations must already exist; canonical tracks and standard vehicles
are populated when their definitions are seeded.

Seeding makes no LFS API calls and needs no LFS OAuth credentials.
`vehicles sync-mods` separately refreshes Vehicle Mods and their covers from
the LFS API, using configured OAuth credentials.

## Locations and track artwork

Each location document owns its shared metadata and nested track configurations.
Definitions and generated outlines live together in `assets/tracks/`:

```yaml
kind: Location
id: BL
name: Blackwood
sequence: 0
# Optional shared location metadata:
# description: ...
# image: ./images/blackwood.webp
tracks:
  - id: BL1
    outline: ./BL1.svg
    # Optional thumbnail, displayed ahead of the outline:
    # image: ./images/blackwood-gp.webp
  - id: BL2
    outline: ./BL2.svg
```

```sh
lfsplanet migrate
lfsplanet seed assets/tracks/*.yaml --dry-run
lfsplanet seed assets/tracks/*.yaml
```

Artwork paths, including nested track paths, are relative to the location YAML
file. SVG, PNG, JPEG, WebP, and AVIF are supported. Track IDs use
`insim_core::Track`. YAML nesting determines each track's location; the track code
does not restrict which location can contain it. Move a track entry to another
location document and reapply to update its stored location. Duplicate locations
or track IDs are rejected across the input batch, so remove the entry from its
previous document when moving it. Standalone `kind: Track`
documents are no longer accepted.

Location rows store their name, optional description and image, and display
sequence. Omitted locations, nested tracks, and optional metadata preserve stored
data. A supplied location name replaces the stored name. Each supplied track
persists its own canonical metadata without changing existing attachment references.
Tracks without artwork still need an explicit nested `id` entry; seeding does not
populate omitted tracks or vehicles. Identical content preserves the current
attachment ID and public URL. Dry runs read and validate assets without uploading.

List stored locations with their track counts, or delete an empty location:

```sh
lfsplanet track-locations list
lfsplanet track-locations delete OTHER --yes
```

Deletion refuses locations that still contain tracks. Move those tracks in YAML
and seed the updated definitions first. Remove the old location definition from
the seed inputs too; seeding it again would recreate the location. Deleting a
location leaves its image attachment for the normal storage garbage collector.

Track API summaries include stored location metadata (`code`, `name`,
`description`, `sequence`, and `image`), plus track `image` and `outline` attachments.
The track picker derives its location filters and their order from these responses.

The frontend uses `image` when present, then `outline`, and otherwise shows a placeholder. Track
artwork is served through `/api/v1/attachments/{uuid}` and is no longer bundled
in the frontend. Deploy the schema migration and seed artwork before relying on
these URLs. The existing SVG files include light/dark colours for standalone
image rendering.

## Browsing locations and tracks

`GET /api/v1/track-locations` returns all stored locations, ordered by `sequence`
and then code. Each item includes `code`, `name`, `description`, `image`, and
`sequence`; locations do not need an era or track configuration to appear.

`GET /api/v1/track-locations/{code}` returns one location and answers 404 when
the code is unknown.

`GET /api/v1/tracks` remains paginated and accepts `location=BL` alongside the
existing `q`, `page`, and `per_page` parameters. Location filtering applies before
pagination and combines with track name/code search. Unknown location codes
return an empty track list.

The `/tracks` directory shows one full-width card per location, ordered by its
seeded sequence. Each card displays its image, name, and description and links to
`/tracks/{code}`. Cards stack their image above the text on small screens; missing
images use the same camera-off placeholder as track artwork.

Each location page shows its metadata and configuration grid, with track name/code
search and pagination reflected in its URL. The standard breadcrumb navigation leads back to
the location directory. Unknown locations show a 404 page.
The era/vehicle track picker continues to derive its location filters from the
eligible tracks returned by the era endpoint.

## Standard vehicle artwork

Standard vehicle definitions sit alongside their artwork in `assets/vehicles/`:

```yaml
kind: Vehicle
id: XFG
image: ./XFG.png
```

```sh
lfsplanet seed assets/vehicles/*.yaml --dry-run
lfsplanet seed assets/vehicles/*.yaml
```

IDs delegate to `insim_core::Vehicle` and must name a standard vehicle. Unknown
IDs and Vehicle Mods are rejected; mod metadata and covers remain owned by the
LFS API sync. File names are explicit YAML paths rather than an importer convention.
Omitted definitions and omitted `image` fields leave stored images untouched.
Each supplied vehicle creates or updates its canonical row, even when `image` is
omitted. Matching bytes retain the existing attachment identity, URL, and fetch timestamp.
Dry runs validate files without uploading or changing vehicle rows.

Standard vehicle images are served through the same attachment endpoint as mod
covers. No track or vehicle artwork is bundled into the frontend. Seed the
artwork before deploying a frontend that depends on these URLs. Local artwork
is seeded exclusively through YAML definitions.

## Community cards

`kind: CommunityCard` documents populate the homepage's **Community & partners**
carousel. Apply them independently with:

```sh
lfsplanet migrate
lfsplanet seed assets/community/*.yaml --dry-run
lfsplanet seed assets/community/*.yaml
```

Each document has a stable lowercase `id`, a `title`, and typed `content`.
Cards share one layout: title and text on the left, with an optional image in a
rectangular image panel on the right. When content has a destination link, the
entire card is a single clickable link; there are no separate buttons inside it.

Supported templates:

| `content.type` | Content fields                                                                | Image         |
| -------------- | ----------------------------------------------------------------------------- | ------------- |
| `partner`      | `description`, `link` (`label`, `url`), optional `fit`                        | Optional logo |
| `image`        | `alt`, optional `description`, optional `link`, and `fit: cover` or `contain` | Required      |
| `announcement` | `body`, optional `link` and `fit`                                             | Optional      |

For example, a community resource card:

```yaml
kind: CommunityCard
id: example-partner
title: Example community project
sequence: 20
enabled: false
sponsored: false
theme: purple
image: ./images/project.webp
content:
  type: partner
  description: A short introduction to the project.
  link:
    label: Visit the project
    url: https://example.com/
```

An image banner uses the same attachment workflow:

```yaml
kind: CommunityCard
id: example-banner
title: Community event
enabled: false
image: ./images/event.webp
content:
  type: image
  alt: Event name, date and location
  description: Join the community for an evening of racing.
  fit: contain
  link:
    label: Event details
    url: https://example.com/event
```

Themes are `neutral` (default), `cyan`, `purple`, and `yellow`; they control the
link hover accent. The image panel has no coloured backing. Every template accepts
`content.fit`: `cover` crops a photo to fill the image panel, while `contain`
preserves the image proportions. Partner and announcement cards default to
`contain`; image cards default to `cover`.
No HTML, arbitrary CSS, or scripts are accepted.
Links accept absolute HTTP(S) URLs without embedded credentials, or site paths
starting with a single `/`. Text is rendered as plain text. Titles are limited to
120 characters; descriptions to 500 and announcement bodies to 1,000.

Images resolve relative to their YAML file and use the same formats, attachment
storage, content reuse, and dry-run behaviour as catalogue artwork. Image cards
require nonempty `alt` text; other templates treat their optional logo as decorative.

### Publication and ordering

Each card supports these independent controls:

```yaml
enabled: true
sequence: 20
starts_at: "2026-11-01T00:00:00Z"
ends_at: "2026-12-01T00:00:00Z"
```

`enabled: false` hides the card regardless of its dates. Lower `sequence` values
appear first in API responses; equal values are ordered by `id`. The homepage
shuffles authored cards on each page load. Upcoming events have a separate
“Racing this week” section. Defaults are `enabled: true` and
`sequence: 0`.

Both date fields are optional. Omit `starts_at` for immediate availability; omit
`ends_at` to keep the card available indefinitely. Supply quoted RFC 3339 timestamps
with `Z` for UTC or an explicit offset such as `+01:00`; dates and local times
without an offset are rejected. The start is inclusive and the end is exclusive.
When both exist, `ends_at` must be later than `starts_at`.

The API evaluates visibility on every request using server time, so scheduling
requires no background job or frontend date logic. An already open homepage picks
up publication changes when reloaded. Seeding a supplied card without its previous
dates clears that schedule.

Defaults are `sequence: 0`, `enabled: true`, and `sponsored: false`. Set
`sponsored: true` for a directly sponsored card; this adds a visible label and
marks its card link as sponsored. These cards do not embed AdSense code.

Each supplied document replaces **all** fields of its stored card: omitting
`image` clears an old image reference, and omitting other optional fields restores
their defaults. Omitting a whole document from a seed batch leaves its row untouched.
To withdraw a card, keep its document and seed it with `enabled: false`; simply
deleting the YAML file does not unpublish it.

`GET /api/v1/community-cards` returns `{ "items": [...] }` containing only enabled cards within their publication window, sorted by `sequence` then `id`. Responses include typed content, presentation
settings, and public attachment URLs. The homepage loads these independently of
statistics. When no cards are available, the community column is hidden and the
spotlight carousel uses the full row. A single card
is displayed without carousel controls. Content changes take effect on the next
page load after seeding; the frontend requires no rebuild.

The bookmarks/link-list template is retired. The presentation migration removes
previously seeded `links` cards; catalogue files with that type are rejected.
`assets/community/preview/` includes temporary examples of the three supported
templates. Load them explicitly with `lfsplanet seed assets/community/preview/*.yaml`.

## Badges

`kind: Badge` defines presentation independently of automatic eligibility:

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

IDs contain 1–80 lowercase letters, digits or hyphens and start with a letter or
number. Every badge needs a `standard` variant. Variants are named presentation
choices, not eligibility rules. Ranking badges also require `gold`, `silver`, and
`bronze`; completion badges use `standard`. The six built-in definitions live in
`assets/badges/`. The application selects the appropriate variant in Rust.

Variant images use the existing catalogue attachment workflow. Images are
optional; missing images render the badge name. SVGs must render independently:
external images cannot inherit the page's `currentColor`. The supplied images
contain their own light/dark colours. Images, names and descriptions resolve at
read time, so presentation changes do not require rebadging or a frontend build.

A supplied badge replaces its name, description, sequence and variants. Omitting
an image clears it. Removing an awarded variant fails rather than invalidating
existing grants. Omitted badge documents leave stored definitions untouched.
Dry runs validate references and assets without uploading or committing.

Seed a definition and attribute a one-off lifetime badge:

```sh
lfsplanet seed assets/badges/*.yaml --dry-run
lfsplanet seed assets/badges/*.yaml
lfsplanet badges grant anniversary LFS_USERNAME
lfsplanet badges grant anniversary LFS_USERNAME --variant standard --description "Winner of the anniversary event"
lfsplanet badges list LFS_USERNAME
lfsplanet badges revoke anniversary LFS_USERNAME
```

Manual grants are lifetime awards, shown beside the player's profile name and
alongside their era badges in rankings and chart results. Granting the same badge
again updates its variant and public description without creating a duplicate.
The optional `--description` is public text; omitting it uses the current catalogue
description. Revoke removes only the manual lifetime grant.

Awards are individual `badge_award` rows referencing `badge_variant` and `badge`,
with explicit player, optional era, origin and calculation source. Automatic
awards remain an era-scoped projection; rebuilding an era replaces only its
automatic rows and preserves manual grants. The ranking qualification settings
remain unchanged apart from referencing badge slugs instead of labels. No rule
expressions or database templates have been introduced.

See the [badge rollout runbook](../deploy/runbooks/catalogue-badges.md) for the
maintenance-window migration and rebuild sequence.

## ZINC tyre choices

Vehicle entries in `assets/zinc/vehicles.yaml` accept an optional `tyres` list:

```yaml
kind: ZincVehicles
classes:
  - name: Example
    vehicles:
      - vehicle: XRR
        points_required: 0
        tyres: [R2, R3]
```

Names use InSim's serde representation: `R1`, `R2`, `R3`, `R4`, `RoadSuper`,
`RoadNormal`, `Hybrid`, and `Knobbly`. Omitted or empty lists allow any compound.
Duplicates, unknown names, and the protocol sentinel `NoChange` are rejected.
Choose compounds the vehicle actually supports; seeding does not verify its
available garage options.

Every wheel must use a permitted compound. Drivers may mix permitted compounds
and switch between them during pit stops. ZINC rejects illegal join requests;
an illegal pit change sends the driver to spectate with a message listing the
permitted choices. Partial changes retain the compounds on unchanged wheels.
Garage hints and the vehicle/combination pages show configured choices.

Run `lfsplanet migrate` before seeding the updated vehicle catalogue. Existing
vehicles remain unrestricted until choices are configured. Combo choices reload
on rotation; restart ZINC after reseeding to refresh its licence ladder too.

## ZINC event XP rate

Admins can use `!xp rate 2` for double points and `!xp rate 1` to return to normal.
`!xp` or `!xp rate` shows the configured rate and the current race's rate.
Rates are whole numbers from 1 to 255 and apply to races starting after the
command. Each race keeps its starting rate, including podium bonuses, even if
an admin changes the setting before everyone finishes.

The rate multiplies eligible finish points and class/podium bonuses. Safety
rating, incident limits, disqualifications, and podium eligibility are unchanged.
Changes are announced to the server; races with a boosted rate also announce it
at the start. The setting lasts across rotations until changed and resets to
normal when ZINC restarts. It does not require reseeding the catalogue.

## Deployment

`just deploy` deploys the application and then runs `deploy/catalogue.py`.
`just deploy-catalogue` runs that catalogue deployment alone, copying definitions
and artwork, synchronizing Vehicle Mods, seeding local artwork, and applying eras
when their files change. Run the application deployment first when schema or
command changes are required.

Existing era replacements require `replace_existing_eras = True` in the deployment
inventory. Review the changes before enabling it and reset it afterwards. If era
seeding fails after the files have been copied, retry `seed` manually on the host;
an unchanged file sync does not retry era seeding.

See [deployment](../deploy/README.md) for setup and release instructions.
