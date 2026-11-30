import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ parent }) => {
  const { ranking } = await parent();
  return {
    title: ranking
      ? `${ranking.title}: rank info & progress`
      : "Ranking not available",
  };
};
