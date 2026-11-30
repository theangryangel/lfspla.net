import { createApi } from "#lib/api.js";

import type { PageLoad } from "./$types";

/** Loads one driver: their public profile and ZINC record. */
export const load: PageLoad = async ({ depends, params, fetch }) => {
  const api = createApi(fetch);
  depends("app:hotlaps");
  const [player, zinc] = await Promise.all([
    api.players.getPlayer({ lfs_username: params.driver }),
    // A ZINC failure shouldn't take the profile down with it.
    api.zinc.getZincDriver({ lfs_username: params.driver }).catch(() => null),
  ]);
  return {
    player,
    zinc,
    title: player.display_name,
  };
};
