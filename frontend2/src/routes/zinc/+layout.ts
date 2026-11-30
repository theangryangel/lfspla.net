import { createApi } from "#lib/api.js";
import type { LayoutLoad } from "./$types";

/**
 * ZINC's headline counts, shown in its navigation on every page. They're
 * loaded once for the section; a failure just leaves them out.
 */
export const load: LayoutLoad = async ({ fetch, parent }) => {
  const api = createApi(fetch);
  const { me } = await parent();
  const username = me.authenticated ? me.player?.lfs_username : null;

  const [racers, races, myDriver] = await Promise.all([
    api.zinc
      .listZincStandings({ per_page: 1 })
      .then((response) => response.pagination.total_items)
      .catch(() => null),
    api.zinc
      .listZincRaces({ per_page: 1 })
      .then((response) => response.pagination.total_items)
      .catch(() => null),
    username
      ? api.zinc
          .getZincDriver({ lfs_username: username })
          .then((response) => ({
            points: response.totals?.points ?? 0,
            safetyRating: response.totals?.safety_rating ?? 2.5,
            position: response.totals?.position ?? null,
          }))
          .catch(() => null)
      : Promise.resolve(null),
  ]);
  return {
    zincFigures: { racers, races },
    zincMyPoints: myDriver?.points ?? null,
    zincMyDriver: myDriver,
  };
};
