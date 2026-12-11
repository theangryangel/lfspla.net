<script lang="ts">
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import LogInIcon from '@lucide/svelte/icons/log-in';
	import Empty from '#lib/components/app/Empty.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import RacesTable from '#lib/components/app/zinc/RacesTable.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import EventsTable from '#lib/components/app/zinc/EventsTable.svelte';
	import { Progress } from '#lib/components/ui/progress/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useSession } from '#lib/session.svelte.js';
	import { safetyRating } from '#lib/zinc.js';
	import SafetyRating from '#lib/components/app/zinc/SafetyRating.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = useSession();

	const progress = $derived.by(() => {
		const driver = data.zincMyDriver;
		if (!driver) return null;
		const vehicles = data.classes.flatMap((cls) => cls.vehicles);
		const thresholds = [
			...new Set(vehicles.map((v) => v.points_required)),
		].sort((a, b) => a - b);
		const nextPoints =
			thresholds.find((points) => points > driver.points) ?? null;
		const previousPoints =
			thresholds.filter((points) => points <= driver.points).at(-1) ?? 0;
		return {
			...driver,
			hasVehicles: vehicles.length > 0,
			safetyBlockedVehicles: vehicles.filter(
				(v) =>
					v.points_required <= driver.points &&
					v.min_safety_rating != null &&
					driver.safetyRating < v.min_safety_rating,
			),
			nextPoints,
			nextVehicles: vehicles.filter((v) => v.points_required === nextPoints),
			remaining: nextPoints == null ? 0 : nextPoints - driver.points,
			percent:
				nextPoints == null
					? 100
					: Math.max(
							0,
							Math.min(
								100,
								((driver.points - previousPoints) /
									(nextPoints - previousPoints)) *
									100,
							),
						),
		};
	});
</script>

<svelte:head><title>ZINC | lfspla.net</title></svelte:head>

<main id="main" class="flex w-full min-w-0 flex-1 flex-col">
	<ZincHeader size="hero">
		<!-- The name, then what it is beside it, split by a rule. -->
		<div class="flex flex-col gap-3 md:flex-row md:items-center md:gap-8">
			<h1 class="zinc-title shrink-0 text-brand-yellow">ZINC</h1>
			<div class="max-w-lg md:border-l md:border-white/20 md:pl-8">
				<p class="text-lg font-semibold md:text-xl">
					Persistent multiplayer racing for Live for Speed.
				</p>
				<p class="mt-1 text-sm leading-relaxed text-white/75 md:text-base">
					Drop in, race across rotating venues, earn points and Safety Rating,
					unlock faster machinery, and build a lasting career record.
				</p>
			</div>
		</div>
	</ZincHeader>

	{#if progress}
		<PageIdentity as="section" label="Your ZINC">
			<div class="max-w-xl space-y-2.5 py-2">
				<div class="flex flex-wrap items-baseline justify-between gap-3">
					<h2 id="zinc-your-progress" class="racing-section-title">
						Your ZINC
					</h2>
					<a
						href="/zinc/vehicles"
						class="inline-flex items-center gap-1 text-sm font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
					>
						Vehicle unlocks
						<ArrowRightIcon class="size-3.5" aria-hidden="true" />
					</a>
				</div>
				{#if progress.hasVehicles}
					{#if progress.nextPoints != null}
						<div class="space-y-1.5">
							<div
								class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5 text-sm"
							>
								<p class="font-semibold">
									Next unlock:
									<span class="font-normal">
										{progress.nextVehicles
											.map((v) =>
												v.min_safety_rating != null
													? `${v.name} (SR ${safetyRating(v.min_safety_rating)}+)`
													: v.name,
											)
											.join(', ')}
									</span>
								</p>
								<p class="text-xs tabular-nums text-foreground">
									{progress.remaining.toLocaleString()}
									{progress.remaining === 1 ? 'point' : 'points'} to go
								</p>
							</div>
							<Progress
								value={progress.percent}
								aria-label="Points progress to next vehicle unlock"
								class="h-1.5 [&_[data-slot=progress-indicator]]:bg-amber-500 dark:[&_[data-slot=progress-indicator]]:bg-brand-yellow"
							/>
						</div>
					{:else}
						<p class="text-sm text-muted-foreground">
							All vehicle points requirements met. Explore the ladder for any
							Safety Rating requirements.
						</p>
					{/if}
					{#if progress.safetyBlockedVehicles.length}
						<p class="text-xs text-muted-foreground">
							Higher SR needed to drive: {progress.safetyBlockedVehicles
								.map(
									(v) =>
										`${v.name} (SR ${safetyRating(v.min_safety_rating!)}+)`,
								)
								.join(', ')}.
						</p>
					{/if}
				{:else}
					<p class="text-sm text-muted-foreground">
						Vehicle unlocks are unavailable.
					</p>
				{/if}
			</div>
			{#snippet highlight()}
				<div class="zinc-my-highlights grid min-w-0 grid-cols-3 lg:w-[36rem]">
					<RecordHighlight
						title="Position"
						variant={progress.position === 1 ? 'purple' : 'neutral'}
						compact
						class="w-auto px-6 lg:w-auto lg:px-8"
					>
						<p class="text-right text-2xl font-bold tabular-nums">
							{progress.position ? `#${progress.position}` : 'Unranked'}
						</p>
					</RecordHighlight>
					<RecordHighlight
						title="ZINC points"
						variant="yellow"
						compact
						class="w-auto px-6 lg:w-auto lg:px-8"
					>
						<p class="text-right text-2xl font-bold tabular-nums">
							{progress.points.toLocaleString()}
						</p>
					</RecordHighlight>
					<RecordHighlight
						title="Safety rating"
						variant="neutral"
						compact
						class="w-auto px-6 lg:w-auto lg:px-8"
					>
						<p class="text-right text-2xl font-bold">
							<SafetyRating value={progress.safetyRating} />
						</p>
					</RecordHighlight>
				</div>
			{/snippet}
		</PageIdentity>
	{:else}
		<PageIdentity as="section" label="Your ZINC">
			<div
				class="flex flex-col justify-between gap-4 py-2 sm:flex-row sm:items-center"
			>
				<div class="space-y-1">
					<h2 id="zinc-your-progress" class="racing-section-title">
						Your ZINC
					</h2>
					<p class="text-sm text-muted-foreground">
						{#if session.signedIn}
							Your ZINC progress is unavailable. Try reloading the page.
						{:else}
							Sign in to see your ZINC points, Safety Rating and next vehicle
							unlock.
						{/if}
					</p>
				</div>
				{#if !session.signedIn}
					<Button
						variant="outline"
						class="shrink-0 self-start sm:self-center"
						onclick={session.signIn}
					>
						<LogInIcon class="size-4" aria-hidden="true" /> Sign in with LFS
					</Button>
				{/if}
			</div>
		</PageIdentity>
	{/if}

	<div
		class="mx-auto grid w-full max-w-screen-2xl gap-8 p-4 md:p-6 lg:grid-cols-2"
	>
		<section aria-labelledby="zinc-standings" class="min-w-0 space-y-3">
			<div class="flex items-baseline justify-between gap-3">
				<h2 id="zinc-standings" class="racing-section-title">Standings</h2>
			</div>
			{#if data.standings.items.length}
				<StandingsTable standings={data.standings.items} />
			{:else}
				<Empty title="No results yet"><p>Be the first on the board.</p></Empty>
			{/if}
		</section>
		<div class="min-w-0 space-y-8">
			{#if data.events?.items.length}
				<section aria-labelledby="zinc-events" class="min-w-0 space-y-3">
					<div class="flex items-baseline justify-between gap-3">
						<h2 id="zinc-events" class="racing-section-title">
							Special events
						</h2>
						<a
							href="/zinc/events"
							class="inline-flex items-center gap-1 text-sm font-medium underline-offset-4 hover:underline"
						>
							All special events<ArrowRightIcon
								class="size-3.5"
								aria-hidden="true"
							/>
						</a>
					</div>
					<EventsTable events={data.events.items} />
				</section>
			{/if}

			<section aria-labelledby="zinc-races" class="min-w-0 space-y-3">
				<div class="flex items-baseline justify-between gap-3">
					<h2 id="zinc-races" class="racing-section-title">Latest races</h2>
				</div>
				{#if data.races.items.length}
					<RacesTable races={data.races.items} />
				{:else}
					<Empty title="No races yet" />
				{/if}
			</section>
		</div>
	</div>
</main>

<style>
	.zinc-title {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: clamp(4.5rem, 10vw, 7rem);
		font-weight: 700;
		font-style: italic;
		line-height: 0.85;
		letter-spacing: -0.035em;
	}
	@media (min-width: 64rem) {
		.zinc-my-highlights {
			padding-left: var(--highlight-slant);
		}
		.zinc-my-highlights :global(.record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
</style>
