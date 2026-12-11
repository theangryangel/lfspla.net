# Design language

Rules for `frontend2`: keep the UI calm, compact, and data-first. Show racing data before decoration, and use spacing and typography before colour.

## Components

UI primitives live in `frontend2/src/lib/components/ui` (originally from shadcn-svelte, backed by Bits UI for interactive controls and native HTML for simple elements). Theme tokens live in `frontend2/src/app.css` and utilities in `frontend2/src/lib/styles/ui.css`. Keep only components the app actually uses and preserve `data-slot` attributes.

## Colours

- **Primary (cyan, `oklch(0.779 0.136 233)`)**: main form actions, selected controls, links, notices, progress. Not for nav hover/active (`accent`) or focus (`ring`).
- **Accent (neutral)**: active navigation, menu items, selected rows.
- **Brand yellow**: `.net` wordmark, active section bar underline, and the "Upload hotlap" trigger only.
- **Status**: `time-best` (purple) for records/P1, `time-pb` (green) for open eras/accepted counts, `destructive` (red) for failures/deletes. Never rely on colour alone — pair with text or icons.

## Actions

Use the quietest button variant that keeps the action clear: `Primary` > `Outline` > `Secondary` > `Ghost` > `Link`, plus `Destructive` for delete/revoke confirmations. Keep one primary action per toolbar.

## Typography

Two fonts, one job each:

- **Barlow Condensed** (bold italic): names things — page titles, section headings, view tabs.
- **Geist**: everything else — buttons, inputs, body copy, tables, numbers (`tabular-nums`, `font-mono` for lap times).

Keep display headings to three levels:

| Level | Class                  | Size | Use                                      |
| ----- | ---------------------- | ---- | ---------------------------------------- |
| 1     | `racing-page-title`    | 30px | Page title                               |
| 2     | `racing-section-title` | 24px | Section headings & section bar mark      |
| 3     | `racing-tab`           | 18px | Section bar links & tabs under a heading |

Actions stay in Geist. Avoid extra uppercase eyebrows or labels that repeat the navigation.

## Page headers

Global Hotlaps & Drag navigation opens the era mega menu on desktop and an
expandable era list on mobile. The `/hotlaps` overview remains available directly.

Every page uses one of four headers:

- **List pages** (drivers, teams, tracks, vehicles, events): page title + actions on one row, then filters.
- **Section overview** (era overview, ZINC overview): hero band (`EraIdentity` / `ZincHeader`) with headline figures and a `SectionBar` along the bottom edge.
- **Section inner pages**: `SectionBar` with the section mark, section links, and actions.
- **Detail pages** (driver, team, track): `PageIdentity` band with `BackLink` to the parent list, `h1`, metadata/actions, and highlights; split content with `DataSplit` (main + side).

Pages using these headers don't need breadcrumbs or a duplicate title band below them.

Zinc event details use a compact `PageIdentity` band and the same `DataSplit`
structure as race details, without a back link or record highlight. The band
contains the format icon, title, ID and status tag; Start and Finish sit in
Taking part. The Events navigation
item provides the way back to the schedule. Event listings use the standard data table and Geist row typography, matching
Zinc races, with compact format icons beside the event names. Each format has a shared mark and accent:
Shortcut uses a cyan route symbol, precision a purple timer, and intermissions
a neutral coffee cup. These identify the format;
event lifecycle status stays separately labelled.

## Layout & dates

- Main shell: `max-w-screen-2xl` with `p-4 md:p-6`, `background` for pages, `card` for contained content, `muted` for quiet surfaces, `h-8` toolbars.
- Format dates via `DateTime` (24-hour clock, browser local timezone): `22 Oct 2026`, `22 Oct 2026, 19:30`, or `19:30` within dated groups (full timestamp in tooltip).
- Maintain visible focus rings, contrast, and accessible labels on icon-only controls.
