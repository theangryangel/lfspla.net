import { Drivetrain, type VehicleClass } from "@lfsplanet/sdk/types";
import { createApi, type HotlapListColumn, type Ordering } from "#lib/api.js";
import {
  clubForTime,
  findTrackClub,
  nextClubTarget,
  parseDragScope,
} from "#lib/drag.js";
import {
  hotlapControlFilterValues,
  parseHotlapControlQuery,
} from "#lib/hotlap-filters.js";
import type { PageLoad } from "./$types";

function parseColumn(
  raw: string | null,
  fallback: HotlapListColumn,
): HotlapListColumn {
  if (raw === "set") return "submitted";
  if (raw === "lap_time" || raw === "submitted" || raw === "driver") {
    return raw;
  }
  return fallback;
}

function parseOrder(raw: string | null, fallback: Ordering): Ordering {
  if (raw === "asc" || raw === "desc") return raw;
  return fallback;
}

export const load: PageLoad = async ({ depends, fetch, parent, url }) => {
  depends("app:hotlaps");
  const { era, activeTrack, me } = await parent();
  const api = createApi(fetch);

  const scope = parseDragScope(url.searchParams.get("scope"));
  const requestedColumn = url.searchParams.get("column");
  const defaultColumn: HotlapListColumn =
    scope === "passes" ? "submitted" : "lap_time";
  const column = parseColumn(requestedColumn, defaultColumn);
  const defaultOrder: Ordering = requestedColumn
    ? "asc"
    : scope === "passes"
      ? "desc"
      : "asc";
  const order = parseOrder(url.searchParams.get("order"), defaultOrder);

  const vehicleClass = (url.searchParams.get("class") || undefined) as
    VehicleClass | undefined;
  const drive = (url.searchParams.get("drive") || undefined) as
    Drivetrain | undefined;
  const vehicle = url.searchParams.get("vehicle")?.toUpperCase() || undefined;
  const activeClub = findTrackClub(
    activeTrack.clubs,
    url.searchParams.get("club"),
  );
  const lfsUsername = url.searchParams.get("lfs_username") || undefined;
  const submittedFrom = url.searchParams.get("submitted_from") || undefined;
  const submittedBefore = url.searchParams.get("submitted_before") || undefined;
  const controlQuery = parseHotlapControlQuery(url.searchParams);
  const pageParam = url.searchParams.get("page");
  const perPageParam = url.searchParams.get("per_page");
  const pageNumber = pageParam ? Math.max(1, Number(pageParam)) : 1;
  const perPage = perPageParam ? Number(perPageParam) : 25;

  const rankedOnly = scope !== "passes";
  const bestPerPlayer = scope === "drivers" && !vehicle;
  const quickestFirst = column === "lap_time" && order === "asc";

  const stripBaseQuery = {
    era_id: era.id,
    track: activeTrack.code,
    state: "valid" as const,
  };

  const boardQuery = {
    ...stripBaseQuery,
    ranked_only: rankedOnly,
    best_per_player: bestPerPlayer,
    vehicle,
    class: vehicleClass,
    drive,
    lfs_username: lfsUsername,
    submitted_from: submittedFrom,
    submitted_before: submittedBefore,
    min_time_ms: activeClub?.min_time_ms ?? undefined,
    max_time_ms: activeClub?.max_time_ms ?? undefined,
    ...controlQuery,
    column,
    order,
  };

  const clubBaseQuery = {
    ...stripBaseQuery,
    ranked_only: true,
    best_per_player: !vehicle,
    vehicle,
    class: vehicleClass,
    drive,
    column: "lap_time" as const,
    order: "asc" as const,
  };

  const [
    board,
    fetchedLeader,
    overallRec,
    fwdRec,
    rwdRec,
    awdRec,
    myBest,
    ...clubSummary
  ] = await Promise.all([
    api.hotlaps.listHotlaps({
      ...boardQuery,
      page: pageNumber,
      per_page: perPage,
    }),
    quickestFirst && pageNumber > 1
      ? api.hotlaps
          .listHotlaps({
            ...boardQuery,
            page: 1,
            per_page: 1,
          })
          .then((res) => res.items[0] ?? null)
          .catch(() => null)
      : Promise.resolve(null),
    api.hotlaps
      .listHotlaps({
        ...stripBaseQuery,
        ranked_only: true,
        best_per_player: true,
        column: "lap_time",
        order: "asc",
        page: 1,
        per_page: 1,
      })
      .then((res) => res.items[0] ?? null)
      .catch(() => null),
    api.hotlaps
      .listHotlaps({
        ...stripBaseQuery,
        ranked_only: true,
        best_per_player: true,
        drive: Drivetrain.FrontWheelDrive,
        column: "lap_time",
        order: "asc",
        page: 1,
        per_page: 1,
      })
      .then((res) => res.items[0] ?? null)
      .catch(() => null),
    api.hotlaps
      .listHotlaps({
        ...stripBaseQuery,
        ranked_only: true,
        best_per_player: true,
        drive: Drivetrain.RearWheelDrive,
        column: "lap_time",
        order: "asc",
        page: 1,
        per_page: 1,
      })
      .then((res) => res.items[0] ?? null)
      .catch(() => null),
    api.hotlaps
      .listHotlaps({
        ...stripBaseQuery,
        ranked_only: true,
        best_per_player: true,
        drive: Drivetrain.AllWheelDrive,
        column: "lap_time",
        order: "asc",
        page: 1,
        per_page: 1,
      })
      .then((res) => res.items[0] ?? null)
      .catch(() => null),
    me.authenticated && me.player
      ? api.hotlaps
          .listHotlaps({
            ...clubBaseQuery,
            lfs_username: me.player.lfs_username,
            page: 1,
            per_page: 1,
          })
          .then((res) => res.items[0] ?? null)
          .catch(() => null)
      : Promise.resolve(null),
    ...activeTrack.clubs.map((club) =>
      api.hotlaps
        .listHotlaps({
          ...clubBaseQuery,
          min_time_ms: club.min_time_ms ?? undefined,
          max_time_ms: club.max_time_ms ?? undefined,
          page: 1,
          per_page: 0,
        })
        .then((res) => ({
          club,
          members: res.pagination.total_items,
        }))
        .catch(() => ({ club, members: 0 })),
    ),
  ]);

  const leader = quickestFirst
    ? pageNumber === 1
      ? (board.items[0] ?? null)
      : fetchedLeader
    : null;

  return {
    board,
    leader,
    scope,
    column,
    order,
    activeClub: activeClub ?? null,
    myBest,
    myClub: myBest ? clubForTime(activeTrack.clubs, myBest.lap_time_ms) : null,
    myNextTarget: myBest
      ? nextClubTarget(activeTrack.clubs, myBest.lap_time_ms)
      : null,
    filters: {
      club: activeClub?.id ?? "",
      class: vehicleClass ?? "",
      drive: drive ?? "",
      vehicle: vehicle ?? "",
      lfs_username: lfsUsername ?? "",
      submitted_from: submittedFrom ?? "",
      submitted_before: submittedBefore ?? "",
      ...hotlapControlFilterValues(controlQuery),
    },
    classRecords: [
      { label: "Overall", drive: "", lap: overallRec },
      { label: "FWD", drive: Drivetrain.FrontWheelDrive, lap: fwdRec },
      { label: "RWD", drive: Drivetrain.RearWheelDrive, lap: rwdRec },
      { label: "AWD", drive: Drivetrain.AllWheelDrive, lap: awdRec },
    ],
    clubSummary,
    title: `${era.title} Drag Strip`,
  };
};
