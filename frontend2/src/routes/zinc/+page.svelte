<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import RacesTable from '#lib/components/app/zinc/RacesTable.svelte';
	import ZincStats from '#lib/components/app/zinc/ZincStats.svelte';
	import ZincSpotlight from '#lib/components/app/zinc/ZincSpotlight.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const figures = $derived([
		{ label: 'Racers', value: data.standings.pagination.total_items },
		{ label: 'Races', value: data.races.pagination.total_items },
		// Placeholder until the API reports it.
		{ label: 'Points earned', value: null },
	]);
	// Placeholders: how each is chosen is still to be decided.
	const spotlights = [
		'Driver of the moment',
		'Team of the moment',
		'Country of the moment',
	];
</script>

<svelte:head><title>ZINC | lfspla.net</title></svelte:head>

<main id="main" class="flex w-full min-w-0 flex-1 flex-col text-white">
	<ZincHeader size="hero">
		<div class="max-w-2xl">
			<h1 class="zinc-title text-brand-yellow">ZINC</h1>
			<p class="mt-4 text-xl font-semibold md:text-2xl">Zinc Is Not CTRA.</p>
			<p class="mt-5 max-w-lg text-base leading-relaxed text-white/75">
				Pick-up racing with persistent progression. Join the server, earn
				points, unlock cars and build your racing record.
			</p>
		</div>
	</ZincHeader>
	<section aria-label="ZINC in numbers" class="mx-auto w-full max-w-screen-2xl">
		<ZincStats {figures} />
	</section>
	<section
		aria-labelledby="zinc-spotlights"
		class="mx-auto w-full max-w-screen-2xl space-y-3 px-4 pt-6 md:px-6"
	>
		<h2 id="zinc-spotlights" class="racing-section-title">Of the moment</h2>
		<div class="grid gap-4 md:grid-cols-3">
			{#each spotlights as label, index (label)}
				<ZincSpotlight number={index + 1} {label} />
			{/each}
		</div>
	</section>
	<div
		class="mx-auto grid w-full max-w-screen-2xl gap-8 p-4 md:p-6 lg:grid-cols-2"
	>
		<section aria-labelledby="zinc-standings" class="min-w-0 space-y-3">
			<div class="flex items-baseline justify-between gap-3">
				<h2 id="zinc-standings" class="racing-section-title">Standings</h2>
				<a
					href="/zinc/standings"
					class="text-sm text-brand-yellow underline-offset-4 hover:underline"
				>
					Full standings
				</a>
			</div>
			{#if data.standings.items.length}
				<StandingsTable standings={data.standings.items} />
			{:else}
				<Empty title="No results yet"><p>Be the first on the board.</p></Empty>
			{/if}
		</section>
		<section aria-labelledby="zinc-races" class="min-w-0 space-y-3">
			<div class="flex items-baseline justify-between gap-3">
				<h2 id="zinc-races" class="racing-section-title">Latest races</h2>
				<span class="flex gap-4 text-sm">
					<a
						href="/zinc/fastest-laps"
						class="text-brand-yellow underline-offset-4 hover:underline"
					>
						Fastest laps
					</a>
					<a
						href="/zinc/races"
						class="text-brand-yellow underline-offset-4 hover:underline"
					>
						All races
					</a>
				</span>
			</div>
			{#if data.races.items.length}
				<RacesTable races={data.races.items} />
			{:else}
				<Empty title="No races yet" />
			{/if}
		</section>
	</div>
</main>

<style>
	.zinc-title {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: clamp(6rem, 15vw, 10rem);
		font-weight: 700;
		font-style: italic;
		line-height: 0.85;
		letter-spacing: -0.035em;
	}
</style>
