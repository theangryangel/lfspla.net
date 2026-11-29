import { createApi } from "#lib/api.js";

import type { PageLoad } from "./$types";

/** Loads one driver's public profile: lifetime totals, per-era record, highlights and ZINC record. */
export const load: PageLoad = async ({ depends, params, fetch, parent }) => {
  const api = createApi(fetch);
  depends("app:hotlaps");
  const [player, zinc] = await Promise.all([
    api.players.getPlayer({ lfs_username: params.driver }),
    // A ZINC failure shouldn't take the profile down with it.
    api.zinc.getZincDriver({ lfs_username: params.driver }).catch(() => null),
  ]);
  const { breadcrumbs } = await parent();
  return {
    player,
    zinc,
    breadcrumbs: [
      ...breadcrumbs,
      {
        label: player.display_name,
        flag: player.flag_code ?? player.country_code,
        href: `/drivers/${encodeURIComponent(params.driver)}`,
      },
    ],
  };
};
