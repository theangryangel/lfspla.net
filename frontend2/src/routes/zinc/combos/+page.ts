import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch }) => {
  const api = createApi(fetch);
  const combos = await api.zinc.listZincCombos();
  return { title: "Rotation | ZINC", combos: combos.items };
};
