<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>Standings | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Standings">
		Points, then wins. Every race counts.
	</ZincHeader>
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		{#if data.standings.items.length}
			<StandingsTable standings={data.standings.items} />
		{:else if data.standings.pagination.total_items > 0}
			<Empty title="No drivers on this page">
				<p>Choose an earlier page.</p>
			</Empty>
		{:else}
			<Empty title="No results yet"><p>Join the server and race.</p></Empty>
		{/if}
		<PaginationControls
			pagination={data.standings.pagination}
			label="drivers"
		/>
	</div>
</main>
