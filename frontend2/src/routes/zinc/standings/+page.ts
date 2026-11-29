import { createApi } from "#lib/api.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ url, fetch }) => {
  const standings = await createApi(fetch).zinc.listZincStandings({
    page: pageParam(url),
    per_page: 50,
  });
  return { title: "ZINC standings", standings };
};
