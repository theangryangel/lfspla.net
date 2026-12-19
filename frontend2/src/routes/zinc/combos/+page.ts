import { createApi } from "#lib/api.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

const PER_PAGE = 20;

export const load: PageLoad = async ({ url, fetch }) => {
  const api = createApi(fetch);
  const filters = {
    q: url.searchParams.get("q")?.trim() ?? "",
    location: url.searchParams.get("location")?.trim() ?? "",
    class: url.searchParams.get("class")?.trim() ?? "",
    vehicle: url.searchParams.get("vehicle")?.trim() ?? "",
  };
  const page = pageParam(url);

  const [combos, locations, classes] = await Promise.all([
    api.zinc.listZincCombos({
      q: filters.q || undefined,
      location: filters.location || undefined,
      class: filters.class || undefined,
      vehicle: filters.vehicle || undefined,
      page,
      per_page: PER_PAGE,
    }),
    api.trackLocations
      .listTrackLocations()
      .then((response) => response.items)
      .catch(() => []),
    api.zinc
      .listZincVehicles()
      .then((response) => response.items)
      .catch(() => []),
  ]);

  return {
    title: "Venues | ZINC",
    filters,
    combos,
    locations,
    classes,
  };
};
