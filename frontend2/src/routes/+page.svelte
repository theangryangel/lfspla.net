<script lang="ts">
	import { onMount } from 'svelte';
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import RecentHotlaps from '#lib/components/app/RecentHotlaps.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import SpotlightCard from '#lib/components/app/SpotlightCard.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import PanelCarousel from '#lib/components/app/PanelCarousel.svelte';
	import CommunityCard from '#lib/components/app/CommunityCard.svelte';
	import RacingThisWeek from '#lib/components/app/RacingThisWeek.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import ZincElement from '#lib/components/app/zinc/ZincElement.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import { venue } from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const communityCards = $derived(data.communityCards);
	const communitySlides = $derived(
		communityCards.map(({ id, title }) => ({ id, title })),
	);
	let autoplayTurn = $state(0);
	onMount(() => {
		// Each pane advances every 8 seconds, with their turns offset by 4 seconds.
		const timer = window.setInterval(() => {
			if (!document.hidden) autoplayTurn += 1;
		}, 4000);
		return () => window.clearInterval(timer);
	});
	const zincStandings = $derived(data.zinc.standings?.items ?? []);
	const lastRace = $derived(data.zinc.races?.items[0]);
	// One figure per part of the site; each colour stands for its section.
	const stats = $derived([
		{
			label: 'Drivers',
			value: data.stats?.drivers,
			variant: 'purple' as const,
		},
		{
			label: 'Hotlaps',
			value: data.stats?.validated_hotlaps,
			variant: 'cyan' as const,
		},
		{
			label: 'ZINC races',
			value: data.stats?.zinc_races,
			variant: 'yellow' as const,
		},
		{ label: 'Teams', value: data.stats?.teams, variant: 'neutral' as const },
	]);
	const spotlightSlides = $derived(data.stats?.spotlights ?? []);
</script>

<PageIdentity label="Community statistics">
	<div class="space-y-3 py-2">
		<h1 class="racing-page-title">A new home for Live for Speed data.</h1>
		<p class="max-w-prose text-muted-foreground">
			A community-built alternative to LFS World: validated hotlaps, ZINC
			pick-up racing, teams and events, and more as the community builds it.
		</p>
	</div>
	{#snippet highlight()}
		<div
			class="home-highlights grid min-w-0 grid-cols-2 gap-2 lg:w-[34rem] lg:gap-x-0 xl:w-[48rem] xl:grid-cols-4"
		>
			{#each stats as stat (stat.label)}
				<RecordHighlight
					title={stat.label}
					variant={stat.variant}
					class="w-auto px-8 lg:w-auto lg:px-10"
				>
					<p class="text-right text-2xl font-bold tabular-nums sm:text-3xl">
						{stat.value == null ? '-' : stat.value.toLocaleString()}
					</p>
				</RecordHighlight>
			{/each}
		</div>
	{/snippet}
</PageIdentity>

<main
	id="main"
	class="mx-auto w-full max-w-screen-2xl min-w-0 flex-1 space-y-10 p-4 md:p-6"
>
	<div class="grid min-w-0 items-stretch gap-x-8 gap-y-10 lg:grid-cols-2">
		<PanelCarousel
			id="home-spotlight"
			autoplayStep={Math.floor(autoplayTurn / 2)}
			label="Community spotlights"
			slides={spotlightSlides.length
				? spotlightSlides.map(({ id, title }) => ({ id, title }))
				: [{ id: 'empty', title: 'Community spotlights' }]}
		>
			{#snippet slideContent(index)}
				{#if spotlightSlides[index]}
					<SpotlightCard card={spotlightSlides[index]} />
				{:else}
					<p class="min-h-30 bg-card p-5 text-sm text-muted-foreground">
						{data.stats
							? 'No spotlights available yet.'
							: 'Spotlights unavailable.'}
					</p>
				{/if}
			{/snippet}
		</PanelCarousel>
		{#if communityCards.length}
			<PanelCarousel
				id="home-community"
				autoplayStep={Math.floor(Math.max(0, autoplayTurn - 1) / 2)}
				label="Community & partners"
				title="Community & partners"
				slides={communitySlides}
			>
				{#snippet slideContent(index)}
					{#if communityCards[index]}
						<CommunityCard card={communityCards[index]} />
					{/if}
				{/snippet}
			</PanelCarousel>
		{/if}
	</div>
	<div class="grid min-w-0 items-start gap-x-8 gap-y-10 xl:grid-cols-3">
		<section class="min-w-0 space-y-3" aria-labelledby="home-hotlaps">
			<h2 id="home-hotlaps" class="racing-section-title flex h-8 items-center">
				<a href="/hotlaps">Hotlaps</a>
			</h2>
			<p class="text-sm text-muted-foreground">
				The latest validated laps across all eras.
			</p>
			<RecentHotlaps laps={data.recentHotlaps} showEra compact />
			<div class="flex justify-end">
				<Button variant="link" href="/hotlaps">
					Explore hotlaps
					<ArrowRightIcon class="size-3.5" aria-hidden="true" />
				</Button>
			</div>
		</section>
		<section aria-labelledby="home-zinc" class="min-w-0 space-y-3">
			<div class="flex items-center gap-3">
				<a href="/zinc" class="flex items-center gap-3">
					<ZincElement size="mini" />
					<h2 id="home-zinc" class="racing-section-title">ZINC</h2>
				</a>
			</div>
			<p class="text-sm text-muted-foreground">
				Pick-up racing with points, licences and a lasting driver record.
			</p>
			{#if lastRace}
				<p class="text-sm text-muted-foreground">
					Latest race at
					<a
						href="/zinc/races/{lastRace.id}"
						class="font-medium text-foreground hover:underline"
					>
						{venue(lastRace)}
					</a>
					on <DateTime value={lastRace.started_at} />
				</p>
				{#if lastRace.winner}
					<div class="flex items-center gap-2 text-sm">
						<span class="text-muted-foreground">Won by</span>
						<DriverCell player={lastRace.winner.player} />
					</div>
				{/if}
			{/if}
			{#if zincStandings.length}
				<StandingsTable standings={zincStandings} compact />
			{:else}
				<Empty title="No ZINC races yet">
					<p>Join the server, earn points, race.</p>
				</Empty>
			{/if}
			<div class="flex flex-wrap items-center justify-end gap-2">
				{#if data.me.zinc_join_url}<a
						href={data.me.zinc_join_url}
						class="text-sm font-medium text-primary underline-offset-4 hover:underline"
					>
						Join server
					</a>{/if}
				<Button variant="link" href="/zinc">
					Explore ZINC
					<ArrowRightIcon class="size-3.5" aria-hidden="true" />
				</Button>
			</div>
		</section>
		<RacingThisWeek
			events={data.upcomingEvents}
			laterEvents={data.upcomingEventsAreLater}
			showEmpty
		/>
	</div>
</main>

<style>
	@media (min-width: 64rem) {
		.home-highlights {
			/* Include the same overlap in every panel, including the first in a row. */
			padding-left: var(--highlight-slant);
		}
		.home-highlights :global(.record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
</style>
