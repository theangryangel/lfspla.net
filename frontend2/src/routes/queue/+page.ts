import { apiErrorMessage, createApi } from "#lib/api.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends, fetch }) => {
  const api = createApi(fetch);
  depends("app:queue");
  try {
    const queue = await api.queue.getQueue();
    return {
      title: "Job queue",
      queue,
      error: null as string | null,
    };
  } catch (cause) {
    return {
      title: "Job queue",
      queue: null,
      error: apiErrorMessage(cause),
    };
  }
};
