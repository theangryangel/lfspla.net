<script lang="ts">
	import EnduranceEvent from '#lib/components/app/zinc/EnduranceEvent.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import { createApi } from '#lib/api.js';
	import type { ZincEventResponse } from '#lib/api.js';
	import { useNow } from '#lib/clock.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let liveSnapshot = $state<ZincEventResponse | null>(null);
	const event = $derived(
		liveSnapshot && liveSnapshot.id === data.event.id
			? liveSnapshot
			: data.event,
	);

	const now = useNow(
		() =>
			event.status === 'live' ||
			(event.status === 'upcoming' && event.scheduled_at !== null),
	);

	$effect(() => {
		if (event.status !== 'live') return;
		const eventId = event.id;
		const api = createApi(undefined, { progress: false });
		let cancelled = false;
		const poll = setInterval(async () => {
			try {
				const fresh = await api.zinc.getZincEvent({ event: eventId });
				if (!cancelled) liveSnapshot = fresh;
			} catch {
				// Keep showing the last good snapshot if a background poll fails.
			}
		}, 30_000);
		return () => {
			cancelled = true;
			clearInterval(poll);
		};
	});
</script>

<svelte:head
	><title>{event.name} | Special events | ZINC | lfspla.net</title></svelte:head
>

<main id="main" class="flex w-full min-w-0 flex-1 flex-col">
	<ZincHeader title={event.name} />

	{#if event.details.format === 'endurance'}
		<EnduranceEvent {event} details={event.details} nowMs={now.ms} />
	{/if}
</main>
