import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, fetch }) => {
  const id = Number(params.team);
  if (!Number.isSafeInteger(id) || id <= 0) error(404, "Team not found");
  try {
    const detail = await createApi(fetch).teams.getTeam({ id });
    return {
      ...detail,
      title: detail.team.name,
    };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 404
        ? 404
        : 502,
      apiErrorMessage(cause),
    );
  }
};
