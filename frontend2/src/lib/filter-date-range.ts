const dayMs = 86_400_000;
const format = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
  year: "numeric",
  timeZone: "UTC",
});

export function dateInput(value: string, exclusiveEnd = false): string {
  const timestamp = Date.parse(value);
  return Number.isFinite(timestamp)
    ? new Date(timestamp - (exclusiveEnd ? 1 : 0)).toISOString().slice(0, 10)
    : "";
}

/** Date-only inputs include the whole final UTC day; either bound may be omitted. */
export function dateRangeValues(
  from: string,
  through: string,
): [string, string] | undefined {
  const start = from ? new Date(`${from}T00:00:00Z`) : undefined;
  const end = through ? new Date(`${through}T00:00:00Z`) : undefined;
  if (
    (start && dateInput(start.toString()) !== from) ||
    (end && dateInput(end.toString()) !== through) ||
    (start && end && +end < +start)
  )
    return undefined;
  return [
    start?.toISOString() ?? "",
    end ? new Date(+end + dayMs).toISOString() : "",
  ];
}

export function dateRangeSummary(from: string, before: string): string {
  const label = (value: string, end = false) => {
    const timestamp = Date.parse(value);
    return Number.isFinite(timestamp)
      ? format.format(timestamp - (end ? 1 : 0))
      : value;
  };
  if (from && before) return `${label(from)} – ${label(before, true)}`;
  if (from) return `From ${label(from)}`;
  if (before) return `Through ${label(before, true)}`;
  return "Any";
}
