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
    ].includes(legacyView ?? "") ||
    url.searchParams.get("mine") === "true"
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
        api.countries.listCountries(),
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
  const [holders, stats, recent] = await Promise.all([
    holdersPromise,
    api.eras.getEraStats({ era: era.id }).catch(() => null),
    api.hotlaps.listHotlaps({
      era_id: era.id,
      state: "valid",
      column: "submitted",
      order: "desc",
      page: 1,
      per_page: 8,
    }),
  ]);
  return {
    eraStats: stats,
    holderView,
    holders: holders.items,
    holderPagination: holders.pagination,
    recent: recent.items,
  };
};
