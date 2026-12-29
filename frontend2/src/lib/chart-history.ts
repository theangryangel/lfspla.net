export interface ChartSelection {
  track: string;
  vehicle: string;
}

function key(era: string) {
  return `hotlap-chart:${era}`;
}

export function lastChart(era: string): ChartSelection | null {
  try {
    const value = JSON.parse(localStorage.getItem(key(era)) ?? "null");
    return typeof value?.track === "string" &&
      typeof value?.vehicle === "string"
      ? { track: value.track, vehicle: value.vehicle }
      : null;
  } catch {
    return null;
  }
}

export function rememberChart(era: string, selection: ChartSelection) {
  try {
    localStorage.setItem(key(era), JSON.stringify(selection));
  } catch {
    // Browsing still works when storage is unavailable.
  }
}
