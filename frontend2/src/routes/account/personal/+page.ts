import { createApi } from "#lib/api.js";

import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, parent }) => {
  const api = createApi(fetch);
  const { me } = await parent();
  return {
    title: "Personal settings",
    countries: me.authenticated
      ? await api.countries.listCountries().then((response) => response.items)
      : [],
  };
};
