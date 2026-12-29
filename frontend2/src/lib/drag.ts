import type { Hotlap, TrackClub, TrackSummary } from "#lib/api.js";
import { lapTime } from "#lib/format.js";

export type DragScope = "drivers" | "cars" | "passes";

export function splitLabel(
  track: Pick<TrackSummary, "splits"> | null | undefined,
  index = 0,
): string {
  return track?.splits[index] || `Split ${index + 1}`;
}

export function findTrackClub(
  clubs: readonly TrackClub[],
  id: string | null | undefined,
): TrackClub | undefined {
  if (!id) return undefined;
  return clubs.find((club) => club.id === id);
}

export function clubForTime(
  clubs: readonly TrackClub[],
  ms: number,
): TrackClub | null {
  return (
    clubs.find(
      (club) =>
        (club.min_time_ms === null || ms >= club.min_time_ms) &&
        (club.max_time_ms === null || ms < club.max_time_ms),
    ) ?? null
  );
}

/** Next quicker club bracket and how many ms must be shaved to enter it. */
export function nextClubTarget(
  clubs: readonly TrackClub[],
  ms: number,
): { club: TrackClub; gapMs: number } | null {
  for (let index = clubs.length - 1; index >= 0; index -= 1) {
    const club = clubs[index];
    if (club.max_time_ms !== null && ms >= club.max_time_ms) {
      return { club, gapMs: ms - (club.max_time_ms - 1) };
    }
  }
  return null;
}

export function clubRangeLabel(club: TrackClub): string {
  const min = club.min_time_ms;
  const max = club.max_time_ms;
  if (min !== null && max !== null) {
    const upper = max - 1;
    if (min < 60_000 && upper < 60_000) {
      const minFormatted = dragTime(min).replace(/s$/, "");
      return `${minFormatted} – ${dragTime(upper)}`;
    }
    return `${dragTime(min)} – ${dragTime(upper)}`;
  }
  if (max !== null) return `< ${dragTime(max)}`;
  if (min !== null) return `${dragTime(min)}+`;
  return "";
}

/** Format drag times in seconds (`9.133s`) under a minute, falling back to `m:ss.mmm`. */
export function dragTime(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "-";
  if (ms >= 60_000) return lapTime(ms);
  const seconds = Math.floor(ms / 1000);
  const millis = String(ms % 1000).padStart(3, "0");
  return `${seconds}.${millis}s`;
}

export function dragDelta(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "-";
  const sign = ms > 0 ? "+" : ms < 0 ? "−" : "";
  return sign + dragTime(Math.abs(ms));
}

/** Derived back-half time (`lap_time_ms - split_1_ms`). */
export function backHalfMs(
  lap: Pick<Hotlap, "split_1_ms" | "lap_time_ms">,
): number | null {
  if (lap.split_1_ms <= 0 || lap.lap_time_ms <= lap.split_1_ms) return null;
  return lap.lap_time_ms - lap.split_1_ms;
}

export function parseDragScope(value: string | null): DragScope {
  if (value === "cars" || value === "passes") return value;
  return "drivers";
}
