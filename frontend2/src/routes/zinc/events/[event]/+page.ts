import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, fetch }) => {
  try {
    const event = await createApi(fetch).zinc.getZincEvent({
      event: params.event,
    });
    return { title: event.name, event };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 404
        ? 404
        : 502,
      apiErrorMessage(cause),
    );
  }
};
