import type { SafetyMode, ZincRaceLength } from "#lib/api.js";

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
export function pageParam(url: URL): number {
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

/** Current driving eligibility; points stay earned while SR can rise or fall. */
export function zincVehicleAvailable(
  vehicle: { points_required: number; min_safety_rating: number | null },
  driver: { points: number; safetyRating: number },
  comboMinimum: number | null = null,
): boolean {
  return (
    driver.points >= vehicle.points_required &&
    driver.safetyRating >=
      Math.max(vehicle.min_safety_rating ?? 0, comboMinimum ?? 0)
  );
}

/**
 * Vehicle ids granted as loaners when a driver has no normally unlocked,
 * SR-eligible vehicles on a combo. Selects all SR-eligible vehicles tied for
 * the lowest `(points_required, min_safety_rating)` requirements.
 */
export function zincLoanerVehicleIds<
  T extends {
    id: string;
    points_required: number;
    min_safety_rating: number | null;
  },
>(
  vehicles: T[],
  driver: { points: number; safetyRating: number },
  comboMinimum: number | null = null,
): Set<string> {
  if (comboMinimum != null && driver.safetyRating < comboMinimum) {
    return new Set();
  }
  const srEligible = vehicles.filter(
    (v) =>
      driver.safetyRating >=
      Math.max(v.min_safety_rating ?? 0, comboMinimum ?? 0),
  );
  if (
    !srEligible.length ||
    srEligible.some((v) => driver.points >= v.points_required)
  ) {
    return new Set();
  }
  let minPoints = Infinity;
  let minSr = Infinity;
  for (const v of srEligible) {
    const sr = Math.max(v.min_safety_rating ?? 0, comboMinimum ?? 0);
    if (
      v.points_required < minPoints ||
      (v.points_required === minPoints && sr < minSr)
    ) {
      minPoints = v.points_required;
      minSr = sr;
    }
  }
  return new Set(
    srEligible
      .filter(
        (v) =>
          v.points_required === minPoints &&
          Math.max(v.min_safety_rating ?? 0, comboMinimum ?? 0) === minSr,
      )
      .map((v) => v.id),
  );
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
