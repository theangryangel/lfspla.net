import { error } from "@sveltejs/kit";
import type { LayoutLoad } from "./$types";

export const load: LayoutLoad = async ({ params, parent }) => {
  const { eras } = await parent();
  const era = eras.find((candidate) => candidate.id === params.era);
  if (!era) error(404, "Era not found");
  return {
    era,
    title: era.title,
  };
};
