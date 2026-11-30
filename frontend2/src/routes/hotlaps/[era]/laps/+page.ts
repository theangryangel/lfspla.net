import { createApi } from "#lib/api.js";
import { redirect } from "@sveltejs/kit";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ fetch, depends, url, params }) => {
  const legacyView = url.searchParams.get("view");
  if (legacyView === "most_hotlapped") {
    const query = new URLSearchParams({
      find_chart: url.searchParams.get("order") === "asc" ? "fewest" : "most",
    });
    redirect(
      307,
      `/hotlaps/${encodeURIComponent(params.era)}?${query}#lap-activity`,
    );
  }
  if (legacyView) {
    const query = new URLSearchParams(url.searchParams);
    query.delete("view");
    if (legacyView === "world_records" || legacyView === "longest_standing")
      query.set("world_records", "true");
    if (legacyView === "mine") query.set("mine", "true");
    if (legacyView === "longest_standing" && !query.has("order"))
      query.set("order", "asc");
    redirect(307, `${url.pathname}${query.size ? `?${query}` : ""}`);
  }
  depends("app:hotlaps");
  const countries = await createApi(fetch).countries.listCountries();
  return { title: "All laps", countries: countries.items };
};
