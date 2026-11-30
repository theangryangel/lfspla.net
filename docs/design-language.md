# Design language

Keep the interface calm, compact, and useful. Show racing data first. Use colour
for actions, status, and identity. These rules apply to `frontend2`.

## Principles

- Show values, tables, rankings, and useful metadata before decoration.
- Keep the home page brief. Show activity and totals straight away.
- Use spacing and type before colour.
- Keep navigation quiet and clear.
- Do not use colour as the only signal.
- Keep the current rounded controls, neutral surfaces, borders, and focus states
  until the racing design is developed.

## Component ownership

`frontend2/src/lib/components/ui` contains our UI component source. Edit these
components directly to evolve the design, keeping Bits UI as the underlying
primitives for interactive behaviour, keyboard navigation, and focus management.
Simple presentational components use native HTML.

Shared theme tokens live in `frontend2/src/app.css`. UI state variants and
utilities live in `frontend2/src/lib/styles/ui.css`; animations use `tw-animate-css`.
The components and CSS originated from shadcn-svelte, with its MIT notice retained
in `frontend2/src/lib/components/ui/LICENSE.md`. There is no dependency on its
package or component generator. Add new components locally using the same
conventions and Bits UI where appropriate.

Keep the UI layer limited to components the application uses. Export unstyled
Bits UI roots directly from each family's index; use Bits UI portals inside
styled content components. Keep local wrappers when they provide styling,
markup, or intentional defaults (such as the tooltip provider's zero delay).
Preserve `data-slot` attributes used by the theme. Avoid copying complete
component families or adding duplicate export names for unused variants.

## Colours

### Primary: cyan

`primary` is for important actions and information.

- Primary form actions, link buttons, selected controls, notices, and progress.
- Do not use it for navigation hover or active states; use `accent`.
- Focus uses `ring`, not `primary`.

```css
--primary: oklch(0.779 0.136 233);
```

### Accent: neutral

`accent` marks active navigation, menu items, selected rows, and quiet
selections. Use `accent-foreground` for active navigation text.

Ghost buttons use `muted` on hover. Table hover uses `muted/50`.

```css
/* Light */
--accent: oklch(0.97 0 0);
--accent-foreground: oklch(0.205 0 0);

/* Dark */
--accent: oklch(0.269 0 0);
--accent-foreground: oklch(0.985 0 0);
```

### Brand yellow

Yellow is for the `.net` wordmark and the Upload hotlap trigger. Do not use it
for links, navigation, focus, or normal form submission. The upload dialog's
submit button is cyan.

### Status colours

- `time-best` (purple): records, first place, and the faster comparison result.
- `time-pb` (green): open-era labels and accepted-upload counts.
- `destructive` (red): rejected, failed, delete, and revoke actions.

Status also needs text, labels, icons, or layout changes.

Player badges have their own colours. Top three standings use podium colours;
the rest use slate.

## Actions

Use the least prominent control that makes the action clear:

1. **Primary**: main action; cyan by default.
2. **Outline**: important secondary action.
3. **Secondary**: visible support action.
4. **Ghost**: utility action, dismissal, or toolbar control.
5. **Link**: cyan text with an underline on hover.

Use **Destructive** for delete and revoke confirmations. One compact toolbar
should usually have one strongest action.

## Typography

Two faces, with one job each:

- **Barlow Condensed** (bold italic) names things: page titles, section
  headings, and labels that say where you are.
- **Geist** does things and carries content: buttons, menu triggers, inputs,
  body text, tables and numbers.

Ask whether text names something or does something. A display face only works
by contrast: the more of it a page has, the less any of it stands out, so keep
it to these three levels and nothing else:

| Level | Class                  | Size | For                                           |
| ----- | ---------------------- | ---- | --------------------------------------------- |
| 1     | `racing-page-title`    | 30px | The page's title                              |
| 2     | `racing-section-title` | 24px | Section headings; a section's mark in its bar |
| 3     | `racing-tab`           | 18px | Section bar links and tabs that name views    |

Tabs that stand in for a section heading take the heading's level: the home
page's activity tabs replace their heading, so they're `racing-section-title`.
The era overview instead has visible "Recent laps", "World record holders" and
"Laps over time" section headings. Its Personal / Nations / Teams toggle sits
beside the holder heading and description, aligned to their bottom edge.
The overview graph is compact; chart discovery opens the same "Find your next hotlap"
dialog from the overview or chart pages instead of adding another full table.
The All laps page uses the shared filter bar, including boolean filters for
world records and the signed-in player's laps. Sorting stays in the column
headers. Tabs
under a visible heading use `racing-tab`. Text side by side in one row shares a
level.

Actions stay in Geist even when they're prominent: "Upload a hotlap" is a
button, not a heading. The main navigation's menu triggers are buttons too;
the destinations inside the menus are names, so they use the display face.

Don't add another voice beside these, such as small tracked capitals above a
title. A label that repeats what the navigation already shows should go.

A section's landing hero may set one oversized display mark of its own (ZINC's
wordmark and headline figures). Everything else uses the three levels.

## Page headers

Every page opens with one of four headers. Pick by what the page is:

- **A list gets a title.** The drivers, teams, tracks, vehicles and events lists open
  with their name at page-title size and their actions ("Create team", Help)
  on the same line, then their filters. No bar: there's nothing to navigate
  between.
- **A section's inner pages get a bar.** ZINC's standings or an era's rankings
  open with a `SectionBar`: the section's mark ("0.8C Hotlaps"), its pages,
  and actions, in one thin row.
- **A section's front page gets a hero.** ZINC's and an era's overview open
  with a large band (`ZincHeader`'s hero, `EraIdentity`): the section's name at
  page-title size, what it is, and its headline figures on the right. Its pages
  run along the bottom edge in a `SectionBar` without a mark, since the hero
  already names it. Its inner pages use the bar, led by the mark.
- **A thing gets a band.** A driver, team or track opens with a `PageIdentity` band: a
  `BackLink` chevron to its list at the start of the title row (labelled "Back to drivers"; always the parent list, never history), the name as the page's `h1` with a muted line under the whole title row, starting at the left edge (username, badges and teams; a team's tag), then one row of links and actions, and its record highlights on the right edge. Its
  content follows on the same page; split it with `DataSplit` (main and side)
  rather than tabs until there's enough to need them. When it covers more than
  one discipline (a driver's hotlaps and ZINC), a `SectionBar` without a mark
  runs full width under the band, one item per discipline, hotlaps first. Each
  view keeps the same shape: what they did on the left, a summary beside it,
  summary first on a phone.

A bar's links follow what a section contains, never how the main
navigation's menus group places: "Explore" groups drivers, teams, tracks and
vehicles in a menu, but they're four separate lists, with no bar between them.
The current link is underlined in brand yellow. A section's actions ("Upload a
hotlap") go at the bar's end, passed as its `actions` snippet; a list's go on
its title row, and a thing's beside its name.

Pages under a header need no breadcrumbs or title block; give a page whose name
the bar already shows a visually hidden `h1`. Don't repeat the header's name in
a band below it: a band under a bar must name something else, such as a
ranking or a chart.

Headers share their structure and vary their skin: ZINC's are always dark over
a photo with the Zn tile; the rest follow the site theme.

## Navigation

- Use `text-sm font-medium`, rounded corners, and compact padding.
- Use `accent` and `accent-foreground` for active items.
- Keep the `ring` focus state.
- Keep breadcrumbs quieter than page actions. Pages with a header from
  [Page headers](#page-headers) don't use them.
- The wordmark links home. Do not add a separate Home item.

## Layout

- Use Geist for text, `tabular-nums` for aligned numbers, and `font-mono` for times.
- Render dates and timestamps through `DateTime`: `22 Oct 2026` for dates and
  `22 Oct 2026, 19:30` for date and time. Use a 24-hour clock and the browser's
  local timezone. Date-only timestamps show the full date and time in a tooltip.
  Within dated groups, use time-only `19:30` with the full timestamp in a tooltip.
- Use `background` for pages, `card` for contained content, and `muted` for quiet surfaces.
- Use rows, dividers, and tables for compact data.
- Use borders for structure.
- Align toolbars to `h-8` beside standard buttons.
- Data pages can use full width; keep the site shell readable.

The main shell uses `max-w-screen-2xl` with `p-4` / `md:p-6`.

## Accessibility

- Check contrast after changing a token or custom colour.
- Keep visible keyboard focus.
- Do not rely on colour alone.
- Give icon-only controls useful labels.

Player badges need a separate accessibility review before claiming every status
has an accessible label.
