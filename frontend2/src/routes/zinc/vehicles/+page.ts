import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch }) => {
  const api = createApi(fetch);
  const classes = await api.zinc.listZincVehicles();
  return { title: "Licences | ZINC", classes: classes.items };
};
