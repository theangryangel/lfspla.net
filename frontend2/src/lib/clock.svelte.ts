/** Reactive wall-clock timestamp (`Date.now()`) that ticks only while `active()` is true. */
export function useNow(active: () => boolean, intervalMs = 1000) {
  let now = $state(Date.now());

  $effect(() => {
    if (!active()) return;
    now = Date.now();
    const timer = setInterval(() => {
      now = Date.now();
    }, intervalMs);
    return () => clearInterval(timer);
  });

  return {
    get ms() {
      return now;
    },
  };
}
