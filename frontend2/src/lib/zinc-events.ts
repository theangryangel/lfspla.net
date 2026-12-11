import type { EventKind, EventStatus } from "#lib/api.js";

export const eventKinds: { value: EventKind; label: string }[] = [
  { value: "shortcut", label: "Shortcut" },
  { value: "precision", label: "Precision timing" },
  { value: "idle", label: "Intermission" },
];

export function eventKindLabel(kind: EventKind): string {
  return eventKinds.find((item) => item.value === kind)?.label ?? kind;
}

export function eventStatusLabel(status: EventStatus): string {
  switch (status) {
    case "scheduled":
    case "paused":
      return "Upcoming";
    case "active":
      return "Now";
    case "awaiting_results":
    case "completed":
      return "Completed";
    case "cancelled":
      return "Cancelled";
  }
}

export function eventStatusDescription(status: EventStatus): string {
  switch (status) {
    case "scheduled":
      return "See the schedule below for this event’s session times.";
    case "active":
      return "This event is active on the Zinc server.";
    case "paused":
      return "See the schedule below for this event’s session times.";
    case "awaiting_results":
      return "This event has finished.";
    case "completed":
      return "This event has finished.";
    case "cancelled":
      return "This event has been cancelled.";
  }
}
