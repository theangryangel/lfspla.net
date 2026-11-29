<script lang="ts">
	import { navigating } from '$app/state';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import RacesTable from '#lib/components/app/zinc/RacesTable.svelte';
	import { setQuery } from '#lib/query.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const loading = $derived(navigating.to?.url.pathname === '/zinc/races');
	const hasFilters = $derived(Object.values(data.filters).some(Boolean));
	const definitions: FilterDefinition[] = [
		{ key: 'track', label: 'Track', placeholder: 'Track code, e.g. BL1' },
		{ key: 'player', label: 'Driver', placeholder: 'LFS username' },
	];
</script>

<svelte:head><title>Races | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Races">Every ZINC race with results.</ZincHeader>
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<FilterBar
			filters={data.filters}
			{loading}
			{definitions}
			label="Race filters"
			onApply={(values) => setQuery({ ...values, page: '' })}
		/>
		<section aria-label="Races" aria-busy={loading} class="space-y-3">
			{#if data.races.items.length}
				<RacesTable races={data.races.items} />
			{:else if data.races.pagination.total_items > 0}
				<Empty title="No races on this page">
					<p>Choose an earlier page.</p>
				</Empty>
			{:else if hasFilters}
				<Empty title="No matching races">
					<p>Try a different track or driver.</p>
					<a
						href="/zinc/races"
						class="text-primary underline underline-offset-4"
					>
						Clear filters
					</a>
				</Empty>
			{:else}
				<Empty title="No races yet" />
			{/if}
			<PaginationControls pagination={data.races.pagination} label="races" />
		</section>
	</div>
</main>
