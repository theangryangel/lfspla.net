import {
  UnauthorizedError,
  NotFoundError,
  ConflictError,
} from "@lfsplanet/sdk/api";
import { createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export type StandingsView = "drivers" | "nations" | "teams";

export const load: PageLoad = async ({
  depends,
  params,
  url,
  fetch,
  parent,
}) => {
  depends("app:hotlaps");
  const value = url.searchParams.get("view");
  const view: StandingsView =
    value === "nations" || value === "teams" ? value : "drivers";
  const empty = { view, players: null, nations: null, teams: null };
  const { ranking } = await parent();
  if (!ranking) return empty;
  const api = createApi(fetch);
  const request = { era: params.era, ranking: params.rank };
  // Each view loads only its standings. An unconfigured ranking has no table;
  // network and server errors still reach the normal error boundary.
  const unavailable = (cause: unknown): null => {
    if (
      cause instanceof UnauthorizedError ||
      cause instanceof NotFoundError ||
      cause instanceof ConflictError
    )
      return null;
    throw cause;
  };
  if (view === "nations")
    return {
      ...empty,
      nations: await api.ranking.nations(request).catch(unavailable),
    };
  if (view === "teams")
    return {
      ...empty,
      teams: await api.ranking.teams(request).catch(unavailable),
    };
  return {
    ...empty,
    players: await api.ranking.players(request).catch(unavailable),
  };
};
