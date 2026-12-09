import { untrack } from "svelte";

let pending = $state(0);
const active = $derived(pending > 0);

export const loading = {
  get active(): boolean {
    return active;
  },
};

/** Each operation owns its completion, including overlapping and aborted requests. */
export function beginLoading(): () => void {
  untrack(() => {
    pending += 1;
  });
  let finished = false;
  return () => {
    if (finished) return;
    finished = true;
    untrack(() => {
      pending -= 1;
    });
  };
}

export function progressFetch(fetch: typeof globalThis.fetch): typeof fetch {
  return async (input, init) => {
    const finish = beginLoading();
    try {
      const response = await fetch(input, init);
      // Fetch resolves at headers. Drain a clone to track the full download,
      // leaving the original response and its metadata intact for the SDK.
      const reader = response.clone().body?.getReader();
      if (!reader) {
        finish();
      } else {
        void (async () => {
          try {
            while (!(await reader.read()).done) {
              // Discard each chunk immediately rather than buffering a second body.
            }
          } catch {
            // The SDK consumes the original body and reports download errors.
          } finally {
            reader.releaseLock();
            finish();
          }
        })();
      }
      return response;
    } catch (cause) {
      finish();
      throw cause;
    }
  };
}
