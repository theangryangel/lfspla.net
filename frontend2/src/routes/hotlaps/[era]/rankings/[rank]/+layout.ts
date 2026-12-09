import { createApi } from "#lib/api.js";
import { NotFoundError } from "@lfsplanet/sdk/api";

import type { LayoutLoad } from "./$types";

/** Loads the ranking's rules and the charts it requires. */
export const load: LayoutLoad = async ({ depends, params, fetch }) => {
  const api = createApi(fetch);
  depends("app:hotlaps");
  const ranking = await api.ranking
    .getEraRanking({
      era: params.era,
      ranking: params.rank,
    })
    .catch((cause) => {
      if (cause instanceof NotFoundError) return null;
      throw cause;
    });
  return {
    ranking,
    title: ranking?.title ?? "Ranking not available",
  };
};
