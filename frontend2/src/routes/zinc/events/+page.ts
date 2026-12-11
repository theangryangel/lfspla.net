import { error } from "@sveltejs/kit";
import { LfsplanetApiError } from "@lfsplanet/sdk";
import {
  apiErrorMessage,
  createApi,
  type EventKind,
  type ZincEventView,
} from "#lib/api.js";
import { eventKinds } from "#lib/zinc-events.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, url }) => {
  const view = url.searchParams.get("view") ?? "upcoming";
  const kind = url.searchParams.get("kind") ?? "";
  if (
    !["upcoming", "past", "all"].includes(view) ||
    (kind && !eventKinds.some((item) => item.value === kind))
  ) {
    error(400, "Choose a valid event view and format.");
  }
  try {
    const events = await createApi(fetch).zinc.listZincEvents({
      view: view as ZincEventView,
      kind: kind ? (kind as EventKind) : undefined,
      page: pageParam(url),
      per_page: 12,
    });
    return { title: "Special events | ZINC", events, view, filters: { kind } };
  } catch (cause) {
    error(
      cause instanceof LfsplanetApiError && cause.statusCode === 400
        ? 400
        : 502,
      apiErrorMessage(cause),
    );
  }
};
