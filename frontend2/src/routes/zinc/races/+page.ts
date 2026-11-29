import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ url, fetch }) => {
  const filters = {
    track: url.searchParams.get("track")?.trim() ?? "",
    player: url.searchParams.get("player")?.trim() ?? "",
  };
  try {
    const races = await createApi(fetch).zinc.listZincRaces({
      track: filters.track || undefined,
      player: filters.player || undefined,
      page: pageParam(url),
      per_page: 25,
    });
    return { title: "ZINC races", races, filters };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 400
        ? 400
        : 502,
      apiErrorMessage(cause),
    );
  }
};
