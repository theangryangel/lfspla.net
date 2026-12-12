import { createApi } from "#lib/api.js";
import { redirect } from "@sveltejs/kit";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends, fetch, parent, url }) => {
  // Preserve bookmarks to the lap browser that previously lived here.
  const legacyView = url.searchParams.get("view");
  if (
    [
      "all",
      "world_records",
      "longest_standing",
      "most_hotlapped",
      "mine",
    ].includes(legacyView ?? "")
  ) {
    redirect(307, `${url.pathname}/laps${url.search}`);
  }
  const api = createApi(fetch);
  depends("app:hotlaps");
  const { era } = await parent();
  const requested = url.searchParams.get("holders");
  const holderView =
    requested === "teams" || requested === "nations" ? requested : "drivers";
  const request = {
    era: era.id,
    page: Number(url.searchParams.get("holders_page") || 1),
    per_page: 10,
  };
  const countriesPromise = api.countries.listCountries();
  const holdersPromise = (async () => {
    if (holderView === "teams") {
      const result = await api.ranking.listEraTeamWorldRecordHolders(request);
      return {
        ...result,
        items: result.items.map((row) => ({
          position: row.position,
          world_records: row.world_records,
          name: row.team.name,
          tag: row.team.tag,
          href: `/teams/${row.team.id}`,
          flag: null,
          country: null,
        })),
      };
    }
    if (holderView === "nations") {
      const [result, countries] = await Promise.all([
        api.ranking.listEraNationWorldRecordHolders(request),
        countriesPromise,
      ]);
      const names = new Map(
        countries.items.map((country) => [country.code, country.name]),
      );
      return {
        ...result,
        items: result.items.map((row) => ({
          position: row.position,
          world_records: row.world_records,
          name: names.get(row.country_code) ?? row.country_code,
          tag: null,
          href: `/hotlaps/${encodeURIComponent(era.id)}/laps?world_records=true&country=${encodeURIComponent(row.country_code)}`,
          flag: row.country_code,
          country: row.country_code,
        })),
      };
    }
    const result = await api.ranking.listEraWorldRecordHolders(request);
    return {
      ...result,
      items: result.items.map((row) => ({
        position: row.position,
        world_records: row.world_records,
        name: row.player.display_name,
        tag: null,
        href: `/drivers/${encodeURIComponent(row.player.lfs_username)}`,
        flag: row.player.flag_code,
        country: row.player.country_code,
      })),
    };
  })();
  const [holders, countries] = await Promise.all([
    holdersPromise,
    countriesPromise,
  ]);
  return {
    holderView,
    holders: holders.items,
    holderPagination: holders.pagination,
    countries: countries.items,
  };
};
