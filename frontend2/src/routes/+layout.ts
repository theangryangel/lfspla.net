import { createApi } from "#lib/api.js";

import type { LayoutLoad } from "./$types";

// Single-page app: no server rendering, no prerendering. The Rust backend serves
// dist/ and falls back to index.html for deep frontend routes.
export const ssr = false;
export const prerender = false;

/**
 * Loads the site-wide data every page needs: who is signed in, which eras exist,
 * and whether a ZINC special event is currently live.
 *
 * All three are cheap, and having them here means `refreshAll()` after a
 * sign-out refreshes the whole tree in one pass.
 */
export const load: LayoutLoad = async ({ fetch }) => {
  const api = createApi(fetch);
  const [me, eras, events] = await Promise.all([
    api.authentication.get(),
    api.eras.listEras().then((response) => response.items),
    api.zinc.listZincEvents().catch(() => null),
  ]);
  const zincLiveEvent =
    events?.items.find((event) => event.status === "live") ?? null;

  return { me, eras, zincLiveEvent };
};
