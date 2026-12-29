import { createApi } from "#lib/api.js";

import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends, fetch }) => {
  const api = createApi(fetch);
  depends("app:hotlaps");
  const [stats, authoredCards, recentHotlaps, latestZincRace] =
    await Promise.all([
      api.stats.getStats().catch(() => null),
      api.communityCards
        .listCommunityCards()
        .then((response) => response.items)
        .catch(() => null),
      api.hotlaps
        .listHotlaps({
          state: "valid",
          is_drag: false,
          column: "submitted",
          order: "desc",
          page: 1,
          per_page: 5,
        })
        .then((response) => response.items)
        .catch(() => null),
      api.zinc
        .listZincRaces({ per_page: 1 })
        .then(async ({ items }) => {
          const race = items[0];
          if (!race) return null;
          const report = await api.zinc
            .getZincRace({ race: race.id })
            .then((response) => response.report)
            .catch(() => null);
          return { race, report };
        })
        .catch(() => null),
    ]);
  // Fisher–Yates gives every ordering equal probability without retaining state.
  function shuffled<T>(items: readonly T[]): T[] {
    const result = [...items];
    for (let index = result.length - 1; index > 0; index -= 1) {
      const other = Math.floor(Math.random() * (index + 1));
      [result[index], result[other]] = [result[other], result[index]];
    }
    return result;
  }
  const communityCards = shuffled(authoredCards ?? []);
  return {
    stats: stats ? { ...stats, spotlights: shuffled(stats.spotlights) } : null,
    communityCards,
    recentHotlaps,
    latestZincRace,
  };
};
