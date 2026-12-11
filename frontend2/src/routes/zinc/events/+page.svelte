<script lang="ts">
	import { navigating } from '$app/state';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import EventsTable from '#lib/components/app/zinc/EventsTable.svelte';
	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import { eventKinds } from '#lib/zinc-events.js';
	import { setQuery } from '#lib/query.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const loading = $derived(navigating.to?.url.pathname === '/zinc/events');
	const items = $derived([
		{
			label: 'Upcoming & active',
			href: '/zinc/events',
			current: data.view === 'upcoming',
		},
		{
			label: 'Past events',
			href: '/zinc/events?view=past',
			current: data.view === 'past',
		},
		{
			label: 'All events',
			href: '/zinc/events?view=all',
			current: data.view === 'all',
		},
	]);
</script>

<svelte:head>
	<title>Special events | ZINC | lfspla.net</title><meta
		name="description"
		content="Special events on the Zinc Live for Speed server. Find upcoming sessions, schedules and event rules."
	/>
</svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Special events" />
	<SectionBar label="Special events" {items} />
	<div class="mx-auto w-full max-w-screen-2xl space-y-5 p-4 md:p-6">
		<div class="space-y-1">
			<h2 class="racing-section-title">
				{data.view === 'past'
					? 'Past events'
					: data.view === 'all'
						? 'All events'
						: 'Upcoming & active events'}
			</h2>
			<p class="max-w-2xl text-sm text-muted-foreground">
				Special sessions alongside everyday Zinc racing. Pick an event for its
				schedule and rules. Times are shown in your local time.
			</p>
		</div>
		<FilterBar
			filters={data.filters}
			{loading}
			definitions={[{ key: 'kind', label: 'Format', options: eventKinds }]}
			label="Event filters"
			onApply={(values) => setQuery({ ...values, page: '' })}
		/>
		<section aria-label="Special events" aria-busy={loading} class="space-y-4">
			{#if data.events.items.length}
				<EventsTable events={data.events.items} />
			{:else if data.events.pagination.total_items > 0}
				<Empty title="No events on this page">
					<p>Choose an earlier page.</p>
				</Empty>
			{:else if data.filters.kind}
				<Empty title="No matching events"><p>Try a different format.</p></Empty>
			{:else}
				<Empty
					title={data.view === 'past'
						? 'No past events yet'
						: 'No events announced'}
				>
					<p>
						{data.view === 'past'
							? 'Finished events will appear here.'
							: 'Check back for the next special session.'}
					</p>
				</Empty>
			{/if}
			<PaginationControls pagination={data.events.pagination} label="events" />
		</section>
	</div>
</main>
