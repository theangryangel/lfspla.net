import { createApi } from "#lib/api.js";

import type { LayoutLoad } from "./$types";

export const load: LayoutLoad = async ({ fetch }) => {
  const api = createApi(fetch);
  const countries = await api.countries
    .listCountries()
    .then((response) => response.items);
  return {
    countries,
    title: "Charts",
  };
};
