import { createContext, type Snippet } from "svelte";
import { SvelteMap } from "svelte/reactivity";

type Panel = {
  order: number;
  placement: "bottom" | "top-right";
  content: Snippet;
};

const [getFloatingPanels, setFloatingPanelsContext] =
  createContext<SvelteMap<symbol, Panel>>();

export function setFloatingPanels() {
  return setFloatingPanelsContext(new SvelteMap<symbol, Panel>());
}

export function useFloatingPanels() {
  return getFloatingPanels();
}
