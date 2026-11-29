import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import { venue } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, fetch }) => {
  const id = Number(params.race);
  if (!Number.isSafeInteger(id) || id <= 0) error(404, "Race not found");
  try {
    const { race, results } = await createApi(fetch).zinc.getZincRace({
      race: id,
    });
    return { title: venue(race), race, results };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 404
        ? 404
        : 502,
      apiErrorMessage(cause),
    );
  }
};
