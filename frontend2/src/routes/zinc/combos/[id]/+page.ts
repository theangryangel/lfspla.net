import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, fetch }) => {
  const api = createApi(fetch);
  try {
    const detail = await api.zinc.getZincCombo({ id: params.id });
    return {
      title: `${detail.combo.circuit.name} | Rotation | ZINC`,
      combo: detail.combo,
      fastestLaps: detail.fastest_laps,
    };
  } catch (cause) {
    if (cause instanceof LfsplanetApiError && cause.statusCode === 404) {
      error(404, "Combo not found");
    }
    error(502, apiErrorMessage(cause));
  }
};
