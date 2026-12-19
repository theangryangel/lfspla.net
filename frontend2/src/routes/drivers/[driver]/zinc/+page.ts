import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, params }) => {
  const api = createApi(fetch);
  const zinc = await api.zinc.getZincDriver({ lfs_username: params.driver });
  return {
    zinc,
    title: `${zinc.player.display_name} | ZINC`,
  };
};
