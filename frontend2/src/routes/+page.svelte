<script lang="ts">
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import RecentHotlaps from '#lib/components/app/RecentHotlaps.svelte';
	import EventsCalendar from '#lib/components/app/EventsCalendar.svelte';
	import Panel from '#lib/components/app/Panel.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import ZincElement from '#lib/components/app/zinc/ZincElement.svelte';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import { venue } from '#lib/zinc.js';
	import type { PageProps } from './$types';
	import CommunityTicker from '#lib/components/app/CommunityTicker.svelte';
	import HomeHighlights from '#lib/components/app/HomeHighlights.svelte';
	import CommunityCard from '#lib/components/app/CommunityCard.svelte';
	import PanelCarousel from '#lib/components/app/PanelCarousel.svelte';

	let { data }: PageProps = $props();
</script>

<main id="main" class="w-full min-w-0 flex-1">
	<h1 class="sr-only">Live for Speed community data</h1>
	<section
		aria-label="Community highlights"
		class="overflow-x-clip border-b bg-card text-card-foreground"
	>
		<div class="mx-auto flex max-w-screen-2xl flex-col lg:h-14 lg:flex-row">
			<div
				class="flex h-14 min-w-0 shrink-0 items-center px-4 md:px-6 lg:flex-1"
			>
				<CommunityTicker spotlights={data.stats?.spotlights ?? []} />
			</div>
			<div class="hidden h-full shrink-0 lg:block">
				<HomeHighlights stats={data.stats} />
			</div>
			<div class="h-14 lg:hidden">
				<HomeHighlights stats={data.stats} tiles />
			</div>
		</div>
	</section>
	<div class="mx-auto w-full max-w-screen-2xl space-y-10 p-4 md:p-6">
		<DataSplit
			class="gap-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]"
			secondaryLabelledBy="home-zinc-race"
		>
			<Panel
				title="Recent hotlaps"
				titleId="home-hotlaps"
				description="The latest validated laps across all eras."
				appearance="data"
				surface={false}
				flush
			>
				<RecentHotlaps laps={data.recentHotlaps} showEra />
				<div class="flex flex-wrap items-center gap-x-6 gap-y-2 pt-3">
					<a
						href="/hotlaps"
						class="inline-flex items-center gap-1.5 text-sm font-medium text-foreground hover:underline"
					>
						Explore hotlap charts and rankings <ArrowRightIcon
							class="size-3.5"
							aria-hidden="true"
						/>
					</a>
					<a
						href="/drag"
						class="inline-flex items-center gap-1.5 text-sm font-medium text-foreground hover:underline"
					>
						Explore drag strip <ArrowRightIcon
							class="size-3.5"
							aria-hidden="true"
						/>
					</a>
				</div>
			</Panel>
			{#snippet secondary()}
				<section aria-labelledby="home-zinc-race" class="space-y-3">
					<header class="flex flex-wrap items-center gap-3">
						<a
							href="/zinc"
							aria-label="ZINC overview"
							class="shrink-0 hover:opacity-80"
						>
							<ZincElement size="mini" />
						</a>
						<h2 id="home-zinc-race" class="racing-section-title">
							{data.latestZincRace ? 'Latest ZINC race' : 'ZINC pick-up racing'}
						</h2>
					</header>
					<div class="space-y-3 border-t pt-3">
						{#if data.latestZincRace}
							{@const latest = data.latestZincRace}
							<div class="space-y-1">
								<h3 class="racing-tab">
									<a
										href={`/zinc/races/${latest.race.id}`}
										class="hover:underline"
									>
										{venue(latest.race)}
									</a>
								</h3>
								<DateTime
									value={latest.race.ended_at}
									class="block text-xs text-muted-foreground"
								/>
							</div>
							{#if latest.report?.summary}
								<p class="text-sm leading-relaxed text-foreground/85">
									{latest.report.summary}
								</p>
							{:else}
								<p class="text-sm text-muted-foreground">
									No race summary available for this session.
								</p>
							{/if}
						{:else}
							<p class="text-sm leading-relaxed text-muted-foreground">
								Pick-up racing with points, Safety Rating, and a lasting driver
								record.
							</p>
						{/if}
						<div class="flex flex-wrap items-center justify-between gap-3">
							<a
								href="/zinc"
								class="inline-flex items-center gap-1.5 text-sm font-medium text-foreground hover:underline"
							>
								Discover ZINC pick-up racing <ArrowRightIcon
									class="size-3.5"
									aria-hidden="true"
								/>
							</a>
							{#if data.me.zinc_join_url}
								<a
									href={data.me.zinc_join_url}
									class="inline-flex items-center gap-1.5 text-sm font-medium text-primary hover:underline"
								>
									Join server <ExternalLinkIcon
										class="size-3.5"
										aria-hidden="true"
									/>
								</a>
							{/if}
						</div>
					</div>
				</section>
			{/snippet}
		</DataSplit>
		{#if data.communityCards.length}
			<PanelCarousel
				id="home-community"
				label="Community and partners"
				slides={data.communityCards.map(({ id, title }) => ({ id, title }))}
			>
				{#snippet slideContent(index)}<CommunityCard
						card={data.communityCards[index]}
					/>{/snippet}
			</PanelCarousel>
		{/if}
		<div>
			<Panel
				title="Online racing"
				titleId="home-events"
				appearance="data"
				surface={false}
				flush
			>
				<EventsCalendar />
			</Panel>
		</div>
	</div>
</main>
