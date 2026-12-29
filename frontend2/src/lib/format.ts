export function lapTime(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "-";
  const minutes = Math.floor(ms / 60000);
  const seconds = String(Math.floor(ms / 1000) % 60).padStart(2, "0");
  return `${minutes}:${seconds}.${String(ms % 1000).padStart(3, "0")}`;
}

/** Format signed gaps; zero is meaningful. */
export function delta(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "-";
  const sign = ms > 0 ? "+" : ms < 0 ? "−" : "";
  return sign + lapTime(Math.abs(ms));
}

/** Text color classes for `time` relative to `other`; smaller is better. */
export function relativeColor(
  time: number | undefined,
  other: number | undefined,
): string {
  if (time === undefined || other === undefined || time === other) return "";
  return time < other
    ? "text-green-700 dark:text-green-400"
    : "text-red-700 dark:text-red-400";
}

export function fileSize(bytes: number): string {
  const mebibyte = 1024 * 1024;
  return bytes < mebibyte
    ? `${(bytes / 1024).toFixed(1)} KiB`
    : `${(bytes / mebibyte).toFixed(1)} MiB`;
}

// Fixed presentation, with the browser's local timezone (no timeZone override).
const dateFormatter = new Intl.DateTimeFormat("en-GB", {
  dateStyle: "medium",
});
const dateTimeFormatter = new Intl.DateTimeFormat("en-GB", {
  dateStyle: "medium",
  timeStyle: "short",
  hourCycle: "h23",
});
const timeFormatter = new Intl.DateTimeFormat("en-GB", {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

export function date(iso: string): string {
  return dateFormatter.format(new Date(iso));
}

export function dateTime(iso: string): string {
  return dateTimeFormatter.format(new Date(iso));
}

export function time(iso: string): string {
  return timeFormatter.format(new Date(iso));
}

export const hotlapStates: Record<
  string,
  {
    label: string;
    variant: "default" | "secondary" | "outline" | "destructive";
  }
> = {
  pending: { label: "Pending", variant: "outline" },
  valid: { label: "Published", variant: "secondary" },
  invalid: { label: "Rejected", variant: "destructive" },
};

export const steeringLabels: Record<string, string> = {
  wheel: "Wheel",
  mouse: "Mouse",
  keyboard: "Keyboard",
  keyboard_stabilised: "Keyboard (stabilised)",
};

export function pageItems<T>(items: T[], requested: number, size = 50) {
  const pages = Math.max(1, Math.ceil(items.length / size));
  const page = Math.min(
    pages,
    Math.max(1, Number.isFinite(requested) ? Math.floor(requested) : 1),
  );
  return {
    items: items.slice((page - 1) * size, page * size),
    pagination: {
      page,
      per_page: size,
      total_items: items.length,
      total_pages: pages,
    },
  };
}

/** Format reported controls and replay conditions. Unknown legacy flags are omitted. */
export function controlTags(hotlap: {
  brake_help_enabled: boolean;
  automatic_gears: boolean;
  manual_shifter: boolean | null;
  axis_clutch: boolean;
  automatic_clutch: boolean;
  driver_side: string;
  abs_enabled: boolean | null;
  wind?: "none" | "weak" | "strong" | null;
  added_mass?: number | null;
  intake_restriction?: number | null;
}): string[] {
  const tags = [hotlap.automatic_gears ? "Auto gears" : "Manual gears"];
  if (hotlap.manual_shifter) tags.push("H-shifter");
  if (hotlap.axis_clutch) tags.push("Axis clutch");
  if (hotlap.automatic_clutch) tags.push("Auto clutch");
  if (hotlap.brake_help_enabled) tags.push("Brake help");
  if (hotlap.abs_enabled) tags.push("ABS");
  tags.push(hotlap.driver_side === "left" ? "LHD" : "RHD");
  if (hotlap.wind === "weak") tags.push("Weak wind");
  else if (hotlap.wind === "strong") tags.push("Strong wind");
  if (hotlap.added_mass && hotlap.added_mass > 0) {
    tags.push(`+${hotlap.added_mass} kg`);
  }
  if (hotlap.intake_restriction && hotlap.intake_restriction > 0) {
    tags.push(`${hotlap.intake_restriction}% rest.`);
  }
  return tags;
}
