import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, params }) => {
  const api = createApi(fetch);
  const [zinc, catalogue] = await Promise.all([
    api.zinc.getZincDriver({ lfs_username: params.driver }),
    api.zinc.listZincVehicles(),
  ]);
  return {
    zinc,
    classes: catalogue.items,
    title: `${zinc.player.display_name} | ZINC`,
  };
};
