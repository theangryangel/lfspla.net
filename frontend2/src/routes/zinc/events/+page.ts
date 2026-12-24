import { error } from "@sveltejs/kit";
import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch }) => {
  try {
    const { items } = await createApi(fetch).zinc.listZincEvents();
    return { title: "Events", events: items };
  } catch (cause) {
    error(502, apiErrorMessage(cause));
  }
};
