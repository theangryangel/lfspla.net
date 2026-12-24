import type { SafetyMode, ZincRaceLength, ZincTimeSetting } from "#lib/api.js";
import { lapTime } from "#lib/format.js";

/** Format a cumulative duration (H:MM:SS.mmm when >= 1 hour, otherwise M:SS.mmm). */
export function durationTime(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "-";
  if (ms < 3_600_000) return lapTime(ms);
  const hours = Math.floor(ms / 3_600_000);
  const minutes = String(Math.floor((ms % 3_600_000) / 60_000)).padStart(
    2,
    "0",
  );
  const seconds = String(Math.floor((ms % 60_000) / 1000)).padStart(2, "0");
  const millis = String(ms % 1000).padStart(3, "0");
  return `${hours}:${minutes}:${seconds}.${millis}`;
}

/** Format a live countdown from `nowMs` to `targetIso`, or null if missing/past. */
export function countdown(
  targetIso: string | null | undefined,
  nowMs: number,
): string | null {
  if (!targetIso) return null;
  const remainingMs = Date.parse(targetIso) - nowMs;
  if (!Number.isFinite(remainingMs) || remainingMs <= 0) return null;
  const totalSecs = Math.floor(remainingMs / 1000);
  const days = Math.floor(totalSecs / 86_400);
  const hours = Math.floor((totalSecs % 86_400) / 3600);
  const mins = Math.floor((totalSecs % 3600) / 60);
  const secs = totalSecs % 60;
  if (days > 0) {
    return `${days}d ${String(hours).padStart(2, "0")}h ${String(mins).padStart(2, "0")}m`;
  }
  if (hours > 0) {
    return `${hours}h ${String(mins).padStart(2, "0")}m ${String(secs).padStart(2, "0")}s`;
  }
  return `${String(mins).padStart(2, "0")}m ${String(secs).padStart(2, "0")}s`;
}

/** "3 laps", "1 hour". */
export function raceLength(length: ZincRaceLength | null | undefined): string {
  if (!length) return "-";
  const { count } = length;
  switch (length.kind) {
    case "laps":
      return `${count} ${count === 1 ? "lap" : "laps"}`;
    case "hours":
      return `${count} ${count === 1 ? "hour" : "hours"}`;
  }
}

/**
 * The curated circuit name when known, otherwise the base track and any layout
 * raced on it.
 */
export function venue(
  race:
    | { circuit: { name: string } }
    | { name?: string | null; track: { name: string }; layout?: string | null },
) {
  if ("circuit" in race) return race.circuit.name;
  if (race.name) return race.name;
  return race.layout ? `${race.track.name} (${race.layout})` : race.track.name;
}

/** "P1", or "DNF" for an unclassified finish. */
export function finish(position: number | null | undefined): string {
  return position ? `P${position}` : "DNF";
}

export function driverHref(username: string): string {
  return `/drivers/${encodeURIComponent(username)}/zinc`;
}

/** A positive page number from the query string, or 1. */
export function pageParam(url: {
  searchParams: Pick<URLSearchParams, "get">;
}): number {
  const page = Number(url.searchParams.get("page") ?? "1");
  return Number.isSafeInteger(page) && page > 0 ? page : 1;
}

/** Human-readable restriction badges for a ZINC vehicle variant. */
export function handicapLabels(vehicle: {
  h_mass: number;
  h_tres: number;
  tyres?: string[];
}): string[] {
  const labels: string[] = [];
  if (vehicle.h_mass > 0) labels.push(`+${vehicle.h_mass} kg`);
  if (vehicle.h_tres > 0) labels.push(`${vehicle.h_tres}% intake`);
  if (vehicle.tyres?.length) labels.push(`Tyres: ${vehicle.tyres.join(" / ")}`);
  return labels;
}

/** Human-readable start order label for a ZINC combo. */
export function startOrderLabel(order: string): string {
  switch (order) {
    case "finish":
      return "Finish order";
    case "reverse":
      return "Reverse grid";
    case "random":
      return "Random grid";
    case "fixed":
      return "Fixed grid";
    default:
      return order;
  }
}

/** Human-readable wind label, or null when wind is off. */
export function windLabel(wind: number): string | null {
  switch (wind) {
    case 1:
      return "Low wind";
    case 2:
      return "High wind";
    default:
      return null;
  }
}

/** Format a safety rating (`0.00`-`4.99`) to two decimal places. */
export function safetyRating(value: number): string {
  return value.toFixed(2);
}

/** Format a signed per-race safety delta (e.g. `+0.18`, `-0.25`, `0.00`). */
export function safetyDelta(value: number): string {
  if (Math.abs(value) < 0.005) return "0.00";
  return `${value > 0 ? "+" : ""}${value.toFixed(2)}`;
}

/** Semantic colour classes for a safety rating (`0.00`-`4.99`). */
export function safetyRatingClass(value: number): string {
  const displayed = Number(safetyRating(value));
  if (displayed >= 2.25) return "text-emerald-700 dark:text-emerald-400";
  if (displayed >= 1.75) return "text-amber-700 dark:text-brand-yellow";
  return "text-red-700 dark:text-red-400";
}

/** Human-readable rotation weight label (e.g. `1x`, `0.5x`, or `Manual only`). */
export function rotationWeightLabel(weight: number): string {
  if (weight <= 0) return "Manual only";
  return `${Number(weight.toFixed(2))}x`;
}

/** Semantic colour classes for a per-race safety rating delta. */
export function safetyDeltaClass(value: number): string {
  if (value >= 0.005) return "text-emerald-700 dark:text-emerald-400";
  if (value <= -0.005) return "text-red-700 dark:text-red-400";
  return "text-muted-foreground";
}

/** Badge label for non-standard safety modes, or null for `standard`. */
export function safetyModeLabel(mode: SafetyMode): string | null {
  switch (mode) {
    case "relaxed":
      return "Relaxed safety";
    case "suspended":
      return "Safety suspended";
    default:
      return null;
  }
}

/** Human-readable label for a ZINC time-of-day setting. */
export function timeSettingLabel(setting: ZincTimeSetting): string {
  if (setting.kind === "live") return "Live";
  const parts: string[] = [];
  if (setting.at) parts.push(setting.at);
  if (setting.date) parts.push(setting.date);
  if (setting.utc != null) {
    parts.push(
      setting.utc === 0
        ? "UTC"
        : `UTC${setting.utc > 0 ? `+${setting.utc}` : setting.utc}`,
    );
  }
  if (setting.speed > 0) parts.push(`${setting.speed}x`);
  return parts.length ? parts.join(" - ") : "Fixed";
}

/** Distinct non-empty class labels present across a list of ZINC vehicles, in order. */
export function distinctClasses(
  vehicles: { class?: string | null }[],
): string[] {
  const seen = new Set<string>();
  for (const vehicle of vehicles) {
    if (vehicle.class) seen.add(vehicle.class);
  }
  return [...seen];
}

/** Format a count with its singular or plural noun (e.g. `1 lap`, `24 laps`). */
export function plural(
  count: number,
  singular: string,
  pluralForm = `${singular}s`,
): string {
  return `${count.toLocaleString()} ${count === 1 ? singular : pluralForm}`;
}
