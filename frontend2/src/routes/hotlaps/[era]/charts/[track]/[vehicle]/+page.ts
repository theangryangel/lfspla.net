import { rememberChart } from "#lib/chart-history.js";
import { NotFoundError } from "@lfsplanet/sdk/api";

import { type CombinationRejection, createApi } from "#lib/api.js";
import {
  hotlapControlFilterValues,
  parseHotlapControlQuery,
} from "#lib/hotlap-filters.js";
import type { BestRequest } from "@lfsplanet/sdk/api";
import { error, redirect } from "@sveltejs/kit";

import type { PageLoad } from "./$types";

export const load: PageLoad = async ({
  depends,
  params,
  url,
  fetch,
  parent,
}) => {
  const api = createApi(fetch);
  depends("app:hotlaps");
  const { era } = await parent();
  const controlQuery = parseHotlapControlQuery(url.searchParams);
  const filters = hotlapControlFilterValues(controlQuery);

  // The leaderboard supplies catalogue metadata even when its page is empty.
  const chart = await api.charts
    .best({
      era: params.era,
      track: params.track,
      vehicle: params.vehicle,
      ...controlQuery,
      page: url.searchParams.get("page")
        ? Number(url.searchParams.get("page"))
        : undefined,
      per_page: url.searchParams.get("per_page")
        ? Number(url.searchParams.get("per_page"))
        : undefined,
      column: (url.searchParams.get("column") ||
        undefined) as BestRequest["column"],
      order: (url.searchParams.get("order") ||
        undefined) as BestRequest["order"],
    })
    .catch((cause) => {
      if (cause instanceof NotFoundError) return null;
      throw cause;
    });
  let reason: CombinationRejection | null = null;
  if (!chart) {
    // Resolve the rejection reason only after the chart lookup misses.
    const check = await api.eras.validateEraCombination({
      era: params.era,
      track: params.track,
      vehicle: params.vehicle,
    });
    if (check.valid) error(404, "Chart not found");
    reason = check.reason ?? "not_offered";
  }
  const track = chart?.chart.track ?? null;
  const vehicle = chart?.chart.vehicle ?? null;

  if (track?.is_drag && vehicle) {
    redirect(
      308,
      `/drag/${encodeURIComponent(params.era)}/${encodeURIComponent(track.code)}/${encodeURIComponent(vehicle.code)}${url.search}`,
    );
  }

  if (chart) {
    rememberChart(params.era, { track: params.track, vehicle: params.vehicle });
  }

  return {
    filters,
    chart,
    track,
    vehicle,
    reason,
    title: `${track?.code ?? params.track} / ${vehicle?.code ?? params.vehicle}`,
  };
};
