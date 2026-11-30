import { createApi } from "#lib/api.js";
import type { LayoutLoad } from "./$types";

/** Shared identity for the driver's hotlap and ZINC pages. */
export const load: LayoutLoad = async ({ depends, params, fetch }) => {
  depends("app:hotlaps");
  const player = await createApi(fetch).players.getPlayer({
    lfs_username: params.driver,
  });
  return { player, title: player.display_name };
};
