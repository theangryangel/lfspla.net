import { error } from "@sveltejs/kit";
import { createApi } from "#lib/api.js";
import type { LayoutLoad } from "./$types";

export const load: LayoutLoad = async ({ params, parent, fetch, depends }) => {
  const { eras } = await parent();
  const era = eras.find((candidate) => candidate.id === params.era);
  if (!era) error(404, "Era not found");
  depends("app:hotlaps");
  const eraStats = await createApi(fetch)
    .eras.getEraStats({ era: era.id })
    .catch(() => null);
  return {
    era,
    eraStats,
    title: era.title,
  };
};
