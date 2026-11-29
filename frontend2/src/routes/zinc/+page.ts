import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

/** The leaders, the latest races and the fastest laps, for the landing page. */
export const load: PageLoad = async ({ fetch }) => {
  const api = createApi(fetch);
  const [standings, races] = await Promise.all([
    api.zinc.listZincStandings({ per_page: 10 }),
    api.zinc.listZincRaces({ per_page: 5 }),
  ]);
  return { title: "ZINC", standings, races };
};
