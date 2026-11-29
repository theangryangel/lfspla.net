import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ url, fetch }) => {
  const filters = { track: url.searchParams.get("track")?.trim() ?? "" };
  try {
    const laps = await createApi(fetch).zinc.listZincFastestLaps({
      track: filters.track || undefined,
    });
    return { title: "ZINC fastest laps", laps: laps.items, filters };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 400
        ? 400
        : 502,
      apiErrorMessage(cause),
    );
  }
};
