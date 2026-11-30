import { createApi } from "#lib/api.js";
import { pageParam } from "#lib/zinc.js";
import type { PageLoad } from "./$types";

export type StandingsView = "drivers" | "nations" | "teams";

function parseView(value: string | null): StandingsView {
  if (value === "nations" || value === "teams") return value;
  return "drivers";
}

export const load: PageLoad = async ({ url, fetch }) => {
  const view = parseView(url.searchParams.get("view"));
  const page = pageParam(url);
  const api = createApi(fetch);

  if (view === "nations") {
    const nations = await api.zinc.listZincNationStandings({
      page,
      per_page: 50,
    });
    return {
      title: "Nation standings | ZINC",
      view,
      drivers: null,
      nations,
      teams: null,
    };
  }

  if (view === "teams") {
    const teams = await api.zinc.listZincTeamStandings({
      page,
      per_page: 50,
    });
    return {
      title: "Team standings | ZINC",
      view,
      drivers: null,
      nations: null,
      teams,
    };
  }

  const drivers = await api.zinc.listZincStandings({
    page,
    per_page: 50,
  });
  return {
    title: "Standings | ZINC",
    view,
    drivers,
    nations: null,
    teams: null,
  };
};
