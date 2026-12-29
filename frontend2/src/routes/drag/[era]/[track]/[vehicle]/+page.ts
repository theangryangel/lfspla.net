import { NotFoundError, type BestRequest } from "@lfsplanet/sdk/api";
import { type CombinationRejection, createApi } from "#lib/api.js";
import {
  hotlapControlFilterValues,
  parseHotlapControlQuery,
} from "#lib/hotlap-filters.js";
import { error, redirect } from "@sveltejs/kit";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends, params, url, fetch }) => {
  const api = createApi(fetch);
  depends("app:hotlaps");

  const controlQuery = parseHotlapControlQuery(url.searchParams);
  const pageParam = url.searchParams.get("page");
  const perPageParam = url.searchParams.get("per_page");

  const chart = await api.charts
    .best({
      era: params.era,
      track: params.track,
      vehicle: params.vehicle,
      ...controlQuery,
      page: pageParam ? Number(pageParam) : undefined,
      per_page: perPageParam ? Number(perPageParam) : undefined,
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
    const check = await api.eras.validateEraCombination({
      era: params.era,
      track: params.track,
      vehicle: params.vehicle,
    });
    if (check.valid) error(404, "Drag chart not found");
    reason = check.reason ?? "not_offered";
  }

  const track = chart?.chart.track ?? null;
  const vehicle = chart?.chart.vehicle ?? null;
  if (track && !track.is_drag && vehicle) {
    redirect(
      308,
      `/hotlaps/${encodeURIComponent(params.era)}/charts/${encodeURIComponent(track.code)}/${encodeURIComponent(vehicle.code)}${url.search}`,
    );
  }

  return {
    chart,
    track,
    vehicle,
    reason,
    filters: hotlapControlFilterValues(controlQuery),
    title: `${vehicle?.name ?? params.vehicle} · ${track?.code ?? params.track} Drag`,
  };
};
