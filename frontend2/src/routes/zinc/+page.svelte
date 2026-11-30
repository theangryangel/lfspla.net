<script lang="ts">
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import LogInIcon from '@lucide/svelte/icons/log-in';
	import Empty from '#lib/components/app/Empty.svelte';
	import FactList from '#lib/components/app/FactList.svelte';
	import RacesTable from '#lib/components/app/zinc/RacesTable.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSpotlight from '#lib/components/app/zinc/ZincSpotlight.svelte';
	import { Progress } from '#lib/components/ui/progress/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useSession } from '#lib/session.svelte.js';
	import { safetyRating } from '#lib/zinc.js';
	import SafetyRating from '#lib/components/app/zinc/SafetyRating.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = useSession();

	// Placeholders: how each is chosen is still to be decided.
	const spotlights = [
		'Driver of the moment',
		'Team of the moment',
		'Country of the moment',
	];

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

	<div class="mx-auto w-full max-w-screen-2xl space-y-6 px-4 pt-6 md:px-6">
		<section aria-labelledby="zinc-your-progress" class="space-y-3">
			<div class="flex items-baseline justify-between gap-3">
				<h2 id="zinc-your-progress" class="racing-section-title">Your ZINC</h2>
				<a
					href="/zinc/vehicles"
					class="inline-flex items-center gap-1 text-sm font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
				>
					Vehicle unlocks <ArrowRightIcon class="size-3.5" aria-hidden="true" />
				</a>
			</div>
			{#if progress}
				{#snippet ratingValue()}<SafetyRating
						value={progress!.safetyRating}
					/>{/snippet}
				{#snippet positionValue()}
					<span
						class={progress!.position === 1
							? 'text-purple-700 dark:text-purple-400'
							: undefined}
					>
						{progress!.position ? `#${progress!.position}` : 'Unranked'}
					</span>
				{/snippet}
				<div
					class="grid min-w-0 gap-6 lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-center xl:grid-cols-[minmax(0,1fr)_24rem]"
				>
					{#if progress.hasVehicles}
						<div class="min-w-0 space-y-2">
							{#if progress.nextPoints != null}
								<div
									class="flex flex-wrap items-baseline justify-between gap-2"
								>
									<p class="text-sm font-semibold">Next vehicle unlock</p>
									<p class="text-xs text-muted-foreground">
										At {progress.nextPoints.toLocaleString()} ZINC points
									</p>
								</div>
								<p class="text-sm">
									{progress.nextVehicles
										.map((v) =>
											v.min_safety_rating != null
												? `${v.name} (SR ${safetyRating(v.min_safety_rating)}+)`
												: v.name,
										)
										.join(', ')}
								</p>
								<Progress
									value={progress.percent}
									aria-label="Points progress to next vehicle unlock"
									class="h-2 [&_[data-slot=progress-indicator]]:bg-amber-500 dark:[&_[data-slot=progress-indicator]]:bg-brand-yellow"
								/>
								<p class="text-xs text-muted-foreground">
									{progress.remaining.toLocaleString()} more {progress.remaining ===
									1
										? 'point'
										: 'points'} to earn.
								</p>
							{:else}
								<p class="text-sm font-semibold">
									All vehicle points requirements met
								</p>
								<p class="text-sm text-muted-foreground">
									Explore the vehicle unlocks to see the full lineup and any
									Safety Rating requirements.
								</p>
							{/if}
							{#if progress.safetyBlockedVehicles.length}
								<p class="text-sm text-muted-foreground">
									Points earned; higher SR needed to drive: {progress.safetyBlockedVehicles
										.map(
											(v) =>
												`${v.name} (SR ${safetyRating(v.min_safety_rating!)}+)`,
										)
										.join(', ')}.
								</p>
							{/if}
						</div>
					{:else}
						<p class="text-sm text-muted-foreground">
							Vehicle unlocks are unavailable.
						</p>
					{/if}
					<FactList
						label="Your ZINC stats"
						facts={[
							{ label: 'ZINC points', value: progress.points.toLocaleString() },
							{
								label: 'Overall position',
								value: positionValue,
							},
							{
								label: 'Safety Rating',
								value: ratingValue,
							},
						]}
					/>
				</div>
			{:else if session.signedIn}
				<div
					class="border border-border bg-card p-5 text-sm text-muted-foreground"
				>
					Your ZINC progress is unavailable. Try reloading the page.
				</div>
			{:else}
				<article
					class="flex flex-col justify-between gap-4 border border-border bg-card p-5 sm:flex-row sm:items-center"
				>
					<p class="text-sm text-muted-foreground">
						Sign in to see your ZINC points, Safety Rating and next vehicle
						unlock.
					</p>
					<Button
						variant="outline"
						class="shrink-0 self-start sm:self-center"
						onclick={session.signIn}
					>
						<LogInIcon class="size-4" aria-hidden="true" /> Sign in with LFS
					</Button>
				</article>
			{/if}
		</section>

		<section aria-labelledby="zinc-spotlights" class="space-y-3">
			<h2 id="zinc-spotlights" class="racing-section-title">Of the moment</h2>
			<div class="grid gap-4 md:grid-cols-3">
				{#each spotlights as label, index (label)}
					<ZincSpotlight number={index + 1} {label} />
				{/each}
			</div>
		</section>
	</div>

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
</style>
