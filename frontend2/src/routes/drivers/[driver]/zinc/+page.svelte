<script lang="ts">
	import DriverProfileHeader from '#lib/components/app/DriverProfileHeader.svelte';
	import ZincLicenceVehicles from '#lib/components/app/zinc/ZincLicenceVehicles.svelte';
	import ZincLicenceSummary from '#lib/components/app/zinc/ZincLicenceSummary.svelte';
	import ZincSummary from '#lib/components/app/zinc/ZincSummary.svelte';
	import ZincRecentRaces from '#lib/components/app/zinc/ZincRecentRaces.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const totals = $derived(data.zinc.totals);
	const driver = $derived({
		points: totals?.points ?? 0,
		safetyRating: totals?.safety_rating ?? 2.5,
	});
	const highlights = $derived([
		{
			label: 'ZINC ranking',
			value: totals ? `#${totals.position.toLocaleString()}` : 'Unranked',
			variant: 'yellow' as const,
		},
		{
			label: 'Licence points',
			value: driver.points.toLocaleString(),
			variant: 'neutral' as const,
		},
	]);
</script>

<DriverProfileHeader player={data.player} {highlights} />
<main
	id="main"
	class="mx-auto grid w-full min-w-0 max-w-screen-2xl flex-1 items-start gap-8 p-4 md:p-6 lg:grid-cols-[minmax(0,1fr)_18rem] xl:gap-10"
>
	<aside
		aria-label="Driver licence and record"
		class="min-w-0 space-y-8 lg:order-2"
	>
		<ZincLicenceSummary classes={data.classes} {driver} linkToLadder />
		{#if totals}
			<section aria-labelledby="record-title" class="space-y-3">
				<h2 id="record-title" class="racing-section-title">Race record</h2>
				<ZincSummary record={data.zinc} {totals} showSafetyRating={false} />
				<a
					href="/zinc/standings"
					class="inline-block text-sm text-primary hover:underline"
				>
					View standings
				</a>
			</section>
		{/if}
	</aside>
	<div class="min-w-0 space-y-8 lg:order-1">
		<ZincLicenceVehicles classes={data.classes} {driver} availableOnly />
		<section
			aria-labelledby="recent-races-title"
			class="min-w-0 space-y-3 border-t pt-6"
		>
			<h2 id="recent-races-title" class="racing-section-title">Recent races</h2>
			{#if data.zinc.recent_races.length}
				<ZincRecentRaces races={data.zinc.recent_races} />
			{:else}
				<Empty title="No ZINC races yet">
					<p>
						<a href="/zinc" class="text-primary hover:underline">
							Join the server to earn points and a ranking.
						</a>
					</p>
				</Empty>
			{/if}
		</section>
	</div>
</main>
