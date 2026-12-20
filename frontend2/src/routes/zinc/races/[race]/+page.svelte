<script lang="ts">
	import AlertTriangleIcon from '@lucide/svelte/icons/alert-triangle';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import ChevronUp from '@lucide/svelte/icons/chevron-up';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import FlagIcon from '@lucide/svelte/icons/flag';
	import GavelIcon from '@lucide/svelte/icons/gavel';
	import HeartHandshakeIcon from '@lucide/svelte/icons/heart-handshake';
	import Minus from '@lucide/svelte/icons/minus';
	import SparklesIcon from '@lucide/svelte/icons/sparkles';
	import ThumbsUpIcon from '@lucide/svelte/icons/thumbs-up';
	import ThumbsDownIcon from '@lucide/svelte/icons/thumbs-down';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import WrenchIcon from '@lucide/svelte/icons/wrench';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import type { RaceMomentKind, ZincRaceResult } from '#lib/api.js';
	import { delta, lapTime } from '#lib/format.js';
	import {
		driverHref,
		finish,
		handicapLabels,
		raceLength,
		safetyDelta,
		safetyDeltaClass,
		safetyModeLabel,
		safetyRating,
	} from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let selectedClass = $state<string | null>(null);

	const classes = $derived.by(() => {
		const seen = new Set<string>();
		for (const row of data.results) {
			if (row.class) seen.add(row.class);
		}
		return [...seen].sort();
	});

	const hasClasses = $derived(classes.length > 0);

	const visibleResults = $derived(
		selectedClass
			? data.results.filter((r) => r.class === selectedClass)
			: data.results,
	);

	const leader = $derived(
		selectedClass
			? visibleResults.find((r) => r.class_position === 1)
			: visibleResults.find((r) => r.finish_position === 1),
	);

	const overallWinner = $derived(
		data.results.find((r) => r.finish_position === 1) ?? null,
	);

	const winnerHandicaps = $derived(
		overallWinner?.zinc_vehicle
			? handicapLabels(overallWinner.zinc_vehicle)
			: [],
	);

	const fastest = $derived(
		Math.min(
			...visibleResults.flatMap((r) =>
				r.best_lap_ms === null ? [] : [r.best_lap_ms],
			),
		),
	);

	const overallFastest = $derived.by(() => {
		let best: ZincRaceResult | null = null;
		for (const row of data.results) {
			if (row.best_lap_ms == null) continue;
			if (!best || row.best_lap_ms < (best.best_lap_ms ?? Infinity)) {
				best = row;
			}
		}
		return best;
	});

	/** Places gained from the grid (negative when lost), if they finished from one. */
	function gained(row: ZincRaceResult): number | null {
		if (!row.finish_position || !row.grid_position) return null;
		return row.grid_position - row.finish_position;
	}

	/** The leader's time; everyone else's gap, or how many laps down. */
	function result(row: ZincRaceResult): string {
		if (row.status === 'dnf') return 'DNF';
		if (row === leader || !leader) return lapTime(row.race_time_ms);
		const down = leader.laps_done - row.laps_done;
		if (down > 0) return `+${down} ${down === 1 ? 'lap' : 'laps'}`;
		if (row.race_time_ms === null || leader.race_time_ms === null) return '-';
		return delta(row.race_time_ms - leader.race_time_ms);
	}

	function momentAccent(kind: RaceMomentKind): string {
		switch (kind) {
			case 'fastest_lap':
				return 'text-purple-700 dark:text-purple-400';
			case 'contact':
				return 'text-red-700 dark:text-red-400';
			case 'yellow_flag':
				return 'text-amber-700 dark:text-amber-300';
			case 'penalty':
				return 'text-orange-700 dark:text-orange-400';
			case 'yield':
				return 'text-emerald-700 dark:text-emerald-400';
			case 'highlight':
				return 'text-amber-700 dark:text-brand-yellow';
			case 'retirement':
				return 'text-muted-foreground';
		}
	}
</script>

<svelte:head>
	<title>{data.race.circuit.name} #{data.race.id} | ZINC | lfspla.net</title>
</svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="{data.race.circuit.name} #{data.race.id}" />

	<PageIdentity label="Race">
		<div class="space-y-3 py-2">
			<div class="flex min-w-0 items-center gap-3">
				<BackLink href="/zinc/races" label="races" />
				<div
					class="hidden w-20 shrink-0 overflow-hidden rounded-sm border border-border sm:block"
				>
					<Thumbnail
						src={data.race.circuit.track.image?.url ??
							data.race.circuit.track.outline?.url}
					/>
				</div>
				<div class="min-w-0 space-y-0.5">
					<div class="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
						<h1 class="racing-page-title min-w-0 break-words">
							{data.race.circuit.name}
						</h1>
						<span
							class="font-mono text-sm font-semibold text-amber-700 dark:text-brand-yellow"
						>
							#{data.race.id}
						</span>
						<span class="font-mono text-sm text-muted-foreground">
							{data.race.circuit.track.code}
						</span>
					</div>
					<p class="text-sm text-muted-foreground">
						{data.race.circuit.track.location.name}
						{#if data.race.circuit.layout}
							- Layout <span class="font-mono text-foreground">
								{data.race.circuit.layout}
							</span>
						{/if}
						{#if data.race.circuit.author}
							<span>
								by <span class="text-foreground">
									{data.race.circuit.author}
								</span>
							</span>
						{/if}
						- <DateTime value={data.race.started_at} />
					</p>
				</div>
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<Badge
					variant="outline"
					class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
				>
					{raceLength(data.race.length)}
				</Badge>
				<Badge variant="secondary">
					{data.race.drivers}
					{data.race.drivers === 1 ? 'driver' : 'drivers'}
				</Badge>
				<span class="ml-1 text-sm text-muted-foreground">Round feedback</span>
				<Badge variant="outline" class="gap-1.5 tabular-nums">
					<ThumbsUpIcon
						class="size-3.5 text-green-700 dark:text-green-400"
						aria-hidden="true"
					/>
					{data.race.upvotes}
					{data.race.upvotes === 1 ? 'upvote' : 'upvotes'}
				</Badge>
				<Badge variant="outline" class="gap-1.5 tabular-nums">
					<ThumbsDownIcon
						class="size-3.5 text-red-700 dark:text-red-400"
						aria-hidden="true"
					/>
					{data.race.downvotes}
					{data.race.downvotes === 1 ? 'downvote' : 'downvotes'}
				</Badge>
				{#if safetyModeLabel(data.race.safety_mode)}
					<Badge
						variant="outline"
						class={data.race.safety_mode === 'suspended'
							? 'border-border bg-muted/50 text-muted-foreground'
							: 'border-sky-500/40 bg-sky-500/10 text-sky-800 dark:border-sky-400/40 dark:bg-sky-400/10 dark:text-sky-200'}
					>
						{safetyModeLabel(data.race.safety_mode)}
					</Badge>
				{/if}
				{#if data.race.combo_id}
					<a
						href="/zinc/combos/{encodeURIComponent(data.race.combo_id)}"
						class="ml-1 text-sm font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
					>
						View venue
					</a>
				{/if}
			</div>
		</div>

		{#snippet highlight()}
			{#if overallWinner || overallFastest}
				<div
					class="race-highlights grid min-w-0 gap-2 sm:grid-cols-2 lg:flex lg:gap-0"
				>
					{#if overallWinner}
						<RecordHighlight
							title="Winner"
							class="w-auto px-6 lg:w-auto lg:px-10"
						>
							<a
								href={driverHref(overallWinner.player.lfs_username)}
								class="relative flex items-center justify-end gap-2 text-lg font-bold hover:underline sm:text-xl"
							>
								<Flag
									code={overallWinner.player.flag_code}
									fallback={overallWinner.player.country_code}
								/>
								<span class="truncate">
									{overallWinner.player.display_name}
								</span>
							</a>
							<p class="relative text-right text-sm opacity-80">
								{overallWinner.vehicle.name}
								{#if winnerHandicaps.length}
									<span class="opacity-85">
										({winnerHandicaps.join(', ')})
									</span>
								{/if}
							</p>
						</RecordHighlight>
					{/if}
					{#if overallFastest}
						<RecordHighlight
							title="Fastest lap"
							variant="purple"
							class="w-auto px-6 lg:w-auto lg:px-10"
						>
							<p
								class="relative text-right font-mono text-xl font-bold whitespace-nowrap tabular-nums sm:text-2xl"
							>
								{lapTime(overallFastest.best_lap_ms)}
							</p>
							<div
								class="relative flex items-center justify-end gap-1.5 text-sm"
							>
								<a
									href={driverHref(overallFastest.player.lfs_username)}
									class="truncate font-medium hover:underline"
								>
									{overallFastest.player.display_name}
								</a>
								{#if overallFastest.best_lap_number}
									<span class="opacity-75">
										- L{overallFastest.best_lap_number}
									</span>
								{/if}
							</div>
						</RecordHighlight>
					{/if}
				</div>
			{/if}
		{/snippet}
	</PageIdentity>

	<div class="mx-auto w-full max-w-screen-2xl p-4 md:p-6">
		<DataSplit secondaryLabelledBy="race-report-heading">
			<section aria-labelledby="race-results-heading" class="space-y-4">
				<div
					class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between"
				>
					<h2 id="race-results-heading" class="racing-section-title">
						Results
					</h2>

					{#if hasClasses}
						<ToggleGroup.Root
							type="single"
							variant="outline"
							aria-label="Filter by class"
							value={selectedClass ?? '__all__'}
							onValueChange={(value) => {
								if (!value) return;
								selectedClass = value === '__all__' ? null : value;
							}}
						>
							<ToggleGroup.Item value="__all__">Overall</ToggleGroup.Item>
							{#each classes as cls (cls)}
								<ToggleGroup.Item value={cls}>{cls}</ToggleGroup.Item>
							{/each}
						</ToggleGroup.Root>
					{/if}
				</div>

				<TableFrame appearance="data">
					<Table.Root aria-label="Results">
						<Table.Header>
							<Table.Row>
								<Table.Head class="whitespace-nowrap">Pos</Table.Head>
								<Table.Head class="w-full">Driver</Table.Head>
								{#if hasClasses}
									<Table.Head class="whitespace-nowrap">Class</Table.Head>
								{/if}
								<Table.Head class="hidden sm:table-cell">Vehicle</Table.Head>
								<Table.Head class="text-right">Result</Table.Head>
								<Table.Head class="hidden text-right md:table-cell">
									Best lap
								</Table.Head>
								<Table.Head class="hidden text-right lg:table-cell">
									Laps
								</Table.Head>
								<Table.Head class="hidden text-right sm:table-cell">
									Points
								</Table.Head>
								<Table.Head
									class="hidden text-right md:table-cell"
									title="Safety Rating change"
								>
									SR
								</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each visibleResults as row (row.player.id)}
								{@const handicaps = row.zinc_vehicle
									? handicapLabels(row.zinc_vehicle)
									: []}
								<Table.Row>
									<Table.Cell class="tabular-nums">
										{@const change = gained(row)}
										{@const displayedPos = selectedClass
											? row.class_position
											: row.finish_position}
										<span class="flex items-center gap-1.5">
											<span class="min-w-8 text-muted-foreground">
												{finish(displayedPos)}
											</span>
											{#if !selectedClass && change !== null}
												<span
													class={[
														'flex items-center text-xs font-semibold',
														change > 0 && 'text-green-700 dark:text-green-400',
														change < 0 && 'text-red-700 dark:text-red-400',
														change === 0 && 'text-muted-foreground',
													]}
													title="Started P{row.grid_position}"
												>
													{#if change > 0}<ChevronUp
															class="size-3.5"
															aria-hidden="true"
														/>{change}<span class="sr-only">
															{change === 1 ? 'place' : 'places'} gained
														</span>
													{:else if change < 0}<ChevronDown
															class="size-3.5"
															aria-hidden="true"
														/>{-change}<span class="sr-only">
															{change === -1 ? 'place' : 'places'} lost
														</span>
													{:else}<Minus
															class="size-3.5"
															aria-hidden="true"
														/><span class="sr-only">
															Held grid position
														</span>{/if}
												</span>
											{/if}
										</span>
									</Table.Cell>
									<Table.Cell class="max-w-0">
										<DriverCell player={row.player} />
									</Table.Cell>
									{#if hasClasses}
										<Table.Cell class="whitespace-nowrap">
											{#if row.class}
												<Badge variant="outline" class="text-xs">
													{row.class}
													{#if row.class_position}
														<span
															class="ml-1 font-mono text-amber-700 dark:text-brand-yellow"
														>
															P{row.class_position}
														</span>
													{/if}
												</Badge>
											{:else}
												<span class="text-muted-foreground">-</span>
											{/if}
										</Table.Cell>
									{/if}
									<Table.Cell class="hidden whitespace-normal sm:table-cell">
										<div class="flex flex-wrap items-center gap-1.5">
											<span>{row.vehicle.name}</span>
											{#each handicaps as label (label)}
												<span
													class="rounded-xs bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-800 dark:bg-amber-400/15 dark:text-amber-200"
												>
													{label}
												</span>
											{/each}
										</div>
									</Table.Cell>
									<Table.Cell class="text-right font-mono tabular-nums">
										{result(row)}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right font-mono tabular-nums md:table-cell {row.best_lap_ms ===
										fastest
											? 'font-semibold text-purple-700 dark:text-purple-400'
											: ''}"
										title={row.best_lap_ms === fastest
											? 'Fastest lap'
											: undefined}
									>
										{lapTime(row.best_lap_ms)}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums lg:table-cell"
									>
										{row.laps_done}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums sm:table-cell"
									>
										{row.points}
									</Table.Cell>
									<Table.Cell
										class={[
											'hidden text-right font-mono font-semibold tabular-nums md:table-cell',
											safetyDeltaClass(row.safety_delta),
										]}
										title="SR after race: {safetyRating(
											row.safety_rating_after,
										)}"
									>
										{safetyDelta(row.safety_delta)}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</TableFrame>
				<p class="text-sm text-muted-foreground">
					Best laps are race laps as LFS timed them, not validated like hotlaps.
					The fastest of the {selectedClass ?? 'race'} is highlighted.
				</p>
			</section>

			{#snippet secondary()}
				<div class="space-y-4">
					<div class="space-y-2">
						<h2 id="race-report-heading" class="racing-section-title">
							Race report
						</h2>
						{#if data.report.summary}
							<p class="text-sm leading-relaxed text-foreground/85">
								{data.report.summary}
							</p>
						{:else}
							<p class="text-sm text-muted-foreground">
								No race summary available for this session.
							</p>
						{/if}
					</div>

					{#if data.race.replay?.url}
						<div>
							<Button
								variant="outline"
								size="sm"
								href={data.race.replay.url}
								download={data.race.replay.original_filename ?? undefined}
							>
								<DownloadIcon class="size-4" aria-hidden="true" />
								Download replay
							</Button>
						</div>
					{/if}

					{#if data.report.moments.length}
						<div class="space-y-2 border-t border-border pt-4">
							<h3 class="racing-tab text-muted-foreground">Key moments</h3>
							<ol class="space-y-2.5">
								{#each data.report.moments as moment, index (index)}
									<li class="flex items-start gap-2.5 text-sm">
										<span
											class={['mt-0.5 shrink-0', momentAccent(moment.kind)]}
											aria-hidden="true"
										>
											{#if moment.kind === 'fastest_lap'}
												<TimerIcon class="size-4" />
											{:else if moment.kind === 'contact'}
												<AlertTriangleIcon class="size-4" />
											{:else if moment.kind === 'yellow_flag'}
												<FlagIcon class="size-4" />
											{:else if moment.kind === 'penalty'}
												<GavelIcon class="size-4" />
											{:else if moment.kind === 'retirement'}
												<WrenchIcon class="size-4" />
											{:else if moment.kind === 'yield'}
												<HeartHandshakeIcon class="size-4" />
											{:else}
												<SparklesIcon class="size-4" />
											{/if}
										</span>
										<div class="min-w-0 flex-1 leading-snug text-foreground/85">
											{#if moment.lap != null}
												<span
													class="mr-1.5 inline-block rounded-xs bg-muted px-1.5 py-0.5 font-mono text-[11px] font-semibold text-foreground/80"
												>
													L{moment.lap}
												</span>
											{/if}
											<span>{moment.text}</span>
										</div>
									</li>
								{/each}
							</ol>
						</div>
					{/if}
				</div>
			{/snippet}
		</DataSplit>
	</div>
</main>

<style>
	@media (min-width: 64rem) {
		.race-highlights :global(.record-highlight + .record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
</style>
