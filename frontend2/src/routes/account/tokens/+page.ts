import { createApi } from "#lib/api.js";

import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, parent }) => {
  const api = createApi(fetch);
  const { me } = await parent();
  return {
    title: "Personal access tokens",
    tokens: me.authenticated
      ? await api.personalAccessTokens
          .listPersonalAccessTokens()
          .then((response) => response.items)
      : [],
  };
};
