import type { ZincRaceLength, ZincTrack } from "#lib/api.js";

/** "3 laps", "1 hour", "Untimed". */
export function raceLength(length: ZincRaceLength | null | undefined): string {
  if (!length) return "-";
  const count = length.count ?? 0;
  switch (length.kind) {
    case "laps":
      return `${count} ${count === 1 ? "lap" : "laps"}`;
    case "hours":
      return `${count} ${count === 1 ? "hour" : "hours"}`;
    case "untimed":
      return "Untimed";
    case "practice":
      return "Practice";
  }
}

/** The track, and the layout raced on it if there was one. */
export function venue(race: { track: ZincTrack; layout?: string | null }) {
  return race.layout ? `${race.track.name} · ${race.layout}` : race.track.name;
}

/** "P1", or "DNF" for an unclassified finish. */
export function finish(position: number | null | undefined): string {
  return position ? `P${position}` : "DNF";
}

export function driverHref(username: string): string {
  return `/drivers/${encodeURIComponent(username)}`;
}

/** A positive page number from the query string, or 1. */
export function pageParam(url: URL): number {
  const page = Number(url.searchParams.get("page") ?? "1");
  return Number.isSafeInteger(page) && page > 0 ? page : 1;
}
