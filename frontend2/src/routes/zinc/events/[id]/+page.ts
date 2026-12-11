import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, params, url }) => {
  const id = Number(params.id);
  if (!Number.isSafeInteger(id) || id <= 0) error(404, "Event not found");
  try {
    const api = createApi(fetch);
    const detail = await api.zinc.getZincEvent({ id });
    const results =
      detail.event.kind === "idle"
        ? null
        : await api.zinc.listZincEventResults({
            id,
            page: pageParam(url),
            per_page: 25,
          });
    return {
      title: `${detail.event.title} | Special events | ZINC`,
      ...detail,
      results,
    };
  } catch (cause) {
    if (cause instanceof LfsplanetApiError && cause.statusCode === 404)
      error(404, "Event not found");
    error(502, apiErrorMessage(cause));
  }
};
