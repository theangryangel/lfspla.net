import { Drivetrain } from "@lfsplanet/sdk/types";
import type { HotlapWind } from "#lib/api.js";
import type { FilterDefinition } from "#lib/filter-bar.js";
import type { ListHotlapsRequest } from "@lfsplanet/sdk/api";
import { steeringLabels } from "#lib/format.js";
import { vehicleClasses } from "#lib/vehicle-explorer.js";

export const windLabels: Record<HotlapWind, string> = {
  none: "No wind",
  weak: "Weak wind",
  strong: "Strong wind",
};

export const driveShortLabels: Partial<Record<Drivetrain, string>> = {
  [Drivetrain.FrontWheelDrive]: "FWD",
  [Drivetrain.RearWheelDrive]: "RWD",
  [Drivetrain.AllWheelDrive]: "AWD",
};

export const driveFilterOptions: { value: Drivetrain; label: string }[] = [
  { value: Drivetrain.FrontWheelDrive, label: "FWD" },
  { value: Drivetrain.RearWheelDrive, label: "RWD" },
  { value: Drivetrain.AllWheelDrive, label: "AWD" },
];

export const driveFilterDefinition: FilterDefinition = {
  key: "drive",
  label: "Drivetrain",
  options: driveFilterOptions,
};

export const vehicleClassFilterDefinition: FilterDefinition = {
  key: "class",
  label: "Class",
  options: Object.entries(vehicleClasses).map(([value, label]) => ({
    value,
    label,
  })),
};

export function parseBoolParam(value: string | null): boolean | undefined {
  if (value === "true") return true;
  if (value === "false") return false;
  return undefined;
}

export type HotlapControlQuery = Pick<
  ListHotlapsRequest,
  | "country"
  | "controller"
  | "wind"
  | "manual_clutch"
  | "manual_shifter"
  | "automatic_gears"
  | "brake_help"
  | "abs_enabled"
>;

/** Shared nation, controller, assist & wind query params extracted from URL search params. */
export function parseHotlapControlQuery(
  searchParams: Pick<URLSearchParams, "get">,
): HotlapControlQuery {
  return {
    country: searchParams.get("country")?.toUpperCase() || undefined,
    controller: searchParams.get("controller") || undefined,
    wind: (searchParams.get("wind") || undefined) as HotlapWind | undefined,
    manual_clutch: parseBoolParam(searchParams.get("manual_clutch")),
    manual_shifter: parseBoolParam(searchParams.get("manual_shifter")),
    automatic_gears: parseBoolParam(searchParams.get("automatic_gears")),
    brake_help: parseBoolParam(searchParams.get("brake_help")),
    abs_enabled: parseBoolParam(searchParams.get("abs_enabled")),
  };
}

/** Serialize parsed control filters to string values for `FilterBar`. */
export function hotlapControlFilterValues(query: HotlapControlQuery) {
  return {
    country: query.country ?? "",
    controller: query.controller ?? "",
    wind: query.wind ?? "",
    manual_clutch:
      query.manual_clutch === undefined ? "" : String(query.manual_clutch),
    manual_shifter:
      query.manual_shifter === undefined ? "" : String(query.manual_shifter),
    automatic_gears:
      query.automatic_gears === undefined ? "" : String(query.automatic_gears),
    brake_help: query.brake_help === undefined ? "" : String(query.brake_help),
    abs_enabled:
      query.abs_enabled === undefined ? "" : String(query.abs_enabled),
  };
}

/** Shared `FilterBar` definitions for nation, controller, assists, and wind. */
export function hotlapControlFilterDefinitions(
  countries: { code: string; name: string }[],
): FilterDefinition[] {
  return [
    {
      key: "country",
      label: "Nation",
      options: countries.map((country) => ({
        value: country.code,
        label: country.name,
      })),
    },
    {
      key: "controller",
      label: "Controller",
      options: Object.entries(steeringLabels).map(([value, label]) => ({
        value,
        label,
      })),
    },
    {
      key: "manual_clutch",
      label: "Clutch",
      options: [
        { value: "true", label: "Manual clutch" },
        { value: "false", label: "Auto clutch" },
      ],
    },
    {
      key: "manual_shifter",
      label: "Shifter",
      options: [
        { value: "true", label: "H-shifter" },
        { value: "false", label: "Non-shifter" },
      ],
    },
    {
      key: "automatic_gears",
      label: "Gears",
      options: [
        { value: "false", label: "Manual gears" },
        { value: "true", label: "Auto gears" },
      ],
    },
    {
      key: "abs_enabled",
      label: "ABS",
      options: [
        { value: "false", label: "No ABS" },
        { value: "true", label: "ABS on" },
      ],
    },
    {
      key: "brake_help",
      label: "Brake help",
      options: [
        { value: "false", label: "No brake help" },
        { value: "true", label: "Brake help on" },
      ],
    },
    {
      key: "wind",
      label: "Wind",
      options: Object.entries(windLabels).map(([value, label]) => ({
        value,
        label,
      })),
    },
  ];
}
