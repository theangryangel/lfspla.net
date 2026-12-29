import { error } from "@sveltejs/kit";
import { createApi, type VehicleSummary } from "#lib/api.js";
import type { LayoutLoad } from "./$types";

export const load: LayoutLoad = async ({
  params,
  parent,
  fetch,
  url,
  depends,
}) => {
  const { eras } = await parent();
  const era = eras.find((candidate) => candidate.id === params.era);
  if (!era || !era.has_drag) error(404, "Drag era not found");
  depends("app:hotlaps");

  const api = createApi(fetch);
  const dragTracks = (
    await api.tracks.listEraTracks({ era: era.id, is_drag: true })
  ).items;
  if (!dragTracks.length) error(404, "No drag strips configured in this era");

  const requestedTrack = (
    params.track ??
    url.searchParams.get("track") ??
    ""
  ).toUpperCase();
  const activeTrack =
    dragTracks.find((candidate) => candidate.code === requestedTrack) ??
    dragTracks[0];

  const [vehiclesResponse, overallQuickest, allPasses, countriesResponse] =
    await Promise.all([
      api.vehicles.listEraVehicles({
        era: era.id,
        track: activeTrack.code,
        limit: 100,
      }),
      api.hotlaps
        .listHotlaps({
          era_id: era.id,
          track: activeTrack.code,
          ranked_only: true,
          best_per_player: true,
          column: "lap_time",
          order: "asc",
          page: 1,
          per_page: 1,
        })
        .catch(() => null),
      api.hotlaps
        .listHotlaps({
          era_id: era.id,
          track: activeTrack.code,
          state: "valid",
          page: 1,
          per_page: 0,
        })
        .catch(() => null),
      api.countries
        .listCountries()
        .then((response) => response.items)
        .catch(() => []),
    ]);

  const dragVehicles = vehiclesResponse.items;
  const vehiclesByCode: Record<string, VehicleSummary> = Object.fromEntries(
    dragVehicles.map((vehicle) => [vehicle.code, vehicle]),
  );

  return {
    era,
    dragTracks,
    activeTrack,
    dragVehicles,
    vehiclesByCode,
    countries: countriesResponse,
    stripStats: {
      quickestOverall: overallQuickest?.items[0] ?? null,
      drivers: overallQuickest?.pagination.total_items ?? null,
      passes: allPasses?.pagination.total_items ?? null,
    },
    title: `${era.title} Drag Strip`,
  };
};
