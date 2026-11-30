import { redirect } from "@sveltejs/kit";
import type { PageLoad } from "./$types";

export const load: PageLoad = ({ url, params }) => {
  // Keep links to the former ZINC tab working.
  if (url.searchParams.get("tab") === "zinc") {
    redirect(307, `/drivers/${encodeURIComponent(params.driver)}/zinc`);
  }
};
