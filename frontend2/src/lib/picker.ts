import { createContext } from "svelte";
import type {
  HotLapDiscipline,
  TrackSummary,
  VehicleSummary,
} from "#lib/api.js";

/** Shared card styling for the track and vehicle grids. */
export const CARD =
  "cursor-pointer w-full overflow-hidden rounded-lg border text-left transition-colors hover:border-ring hover:bg-accent/40 focus-visible:outline-2 focus-visible:outline-ring aria-[current=true]:border-primary aria-[current=true]:ring-1 aria-[current=true]:ring-primary";

/** Which half of a combination an opener wants changed. */
export type PickerMode = "combination" | "track" | "vehicle";

export interface PickerRequest {
  /** Changing one half alone needs both, so a request missing either browses. */
  mode?: PickerMode;
  discipline?: HotLapDiscipline;
  track?: TrackSummary | null;
  vehicle?: VehicleSummary | null;
  /** The control that asked, so closing can hand focus back to it. */
  from?: HTMLElement | null;
}

export interface CombinationPicker {
  open: (request?: PickerRequest) => void;
}

const [getCombinationPicker, setCombinationPickerContext] =
  createContext<CombinationPicker>();

export function setCombinationPicker(picker: CombinationPicker) {
  setCombinationPickerContext(picker);
}

/** The era's one picker dialog. Only components below the provider can ask. */
export function useCombinationPicker(): CombinationPicker {
  return getCombinationPicker();
}

export type ChartFinderRequest = {
  from?: HTMLElement | null;
  mode?: "unclaimed" | "fewest" | "most";
};

const [getChartFinder, setChartFinderContext] = createContext<{
  open: (request?: ChartFinderRequest) => void;
}>();

export const setChartFinder = setChartFinderContext;
export const useChartFinder = getChartFinder;
