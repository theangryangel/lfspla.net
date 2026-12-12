export type FilterOption = {
  value: string;
  label: string;
  description?: string;
};
export type FilterDefinition = {
  key: string;
  label: string;
  placeholder?: string;
  /** Adding enables the filter; removing its chip disables it. */
  boolean?: boolean;
  /** UTC date bounds named key_from and key_before. */
  dateRange?: boolean;
  options?: FilterOption[];
  loadOptions?: (query: string, signal: AbortSignal) => Promise<FilterOption[]>;
  range?: {
    unit: string;
    slider: { ceiling: number; step: number };
  };
};
export type FilterSort = {
  key: string;
  label: string;
  defaultValue: string;
  options: FilterOption[];
};

/** All URL parameters belonging to one filter chip. */
export function filterKeys(definition: FilterDefinition): string[] {
  if (definition.dateRange)
    return [`${definition.key}_from`, `${definition.key}_before`];
  if (definition.range)
    return [`min_${definition.key}`, `max_${definition.key}`];
  return [definition.key];
}
