<script lang="ts">
	import AlertTriangleIcon from '@lucide/svelte/icons/alert-triangle';
	import FlagIcon from '@lucide/svelte/icons/flag';
	import GavelIcon from '@lucide/svelte/icons/gavel';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import ZincEventStatusBadge from '#lib/components/app/zinc/ZincEventStatusBadge.svelte';
	import ZincMomentsList from '#lib/components/app/zinc/ZincMomentsList.svelte';
	import ZincVehicleBadges from '#lib/components/app/zinc/ZincVehicleBadges.svelte';
	import ZincVehicleCard from '#lib/components/app/zinc/ZincVehicleCard.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import type {
		ZincEnduranceDetails,
		ZincEnduranceStanding,
		ZincEventResponse,
	} from '#lib/api.js';
	import { delta, lapTime } from '#lib/format.js';
	import {
		countdown,
		distinctClasses,
		durationTime,
		finish,
		plural,
		windLabel,
	} from '#lib/zinc.js';

	let {
		event,
		details,
		nowMs,
	}: {
		event: ZincEventResponse;
		details: ZincEnduranceDetails;
		nowMs: number;
	} = $props();

	let selectedClass = $state<string | null>(null);

	const wind = $derived(windLabel(details.wind));
	const leader = $derived(details.standings[0] ?? null);
	const fastestMs = $derived(details.fastest_lap?.best_lap_ms ?? null);

	const timeLeft = $derived(
		event.status === 'live' ? countdown(event.ends_at, nowMs) : null,
	);
	const startsIn = $derived(
		event.status === 'upcoming' ? countdown(event.scheduled_at, nowMs) : null,
	);

	const classes = $derived(distinctClasses(details.vehicles));

	const visibleVehicles = $derived(
		selectedClass
			? details.vehicles.filter((v) => v.class === selectedClass)
			: details.vehicles,
	);

	function gap(row: ZincEnduranceStanding): string {
		if (!leader || row.position === 1) return '-';
		const lapDiff = leader.laps_done - row.laps_done;
		if (lapDiff > 0) return `-${plural(lapDiff, 'lap')}`;
		return delta(row.total_time_ms - leader.total_time_ms);
	}
</script>

<PageIdentity label="Endurance event">
	<div class="flex flex-col items-start gap-4 py-2 sm:flex-row sm:gap-6">
		<Thumbnail
			src={details.circuit.track.image?.url ??
				details.circuit.track.outline?.url}
			fit="cover"
			class="w-32 shrink-0 rounded-md sm:w-40"
		/>
		<div class="min-w-0 flex-1 space-y-3">
			<div class="space-y-1">
				<div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
					<BackLink href="/zinc/events" label="events" />
					<h1 class="racing-page-title min-w-0 break-words">
						{event.name}
					</h1>
					<ZincEventStatusBadge status={event.status} />
				</div>
				<p class="text-sm text-muted-foreground">
					<span class="font-medium text-foreground">
						{details.circuit.name}
					</span>
					<span class="ml-1 font-mono text-xs">
						{details.circuit.track.code}
					</span>
					- {details.circuit.track.location.name}
					{#if details.circuit.layout}
						- Layout <span class="font-mono text-foreground">
							{details.circuit.layout}
						</span>
					{/if}
					{#if details.circuit.author}
						<span>
							by <span class="text-foreground">{details.circuit.author}</span>
						</span>
					{/if}
				</p>
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<Badge
					variant="outline"
					class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
				>
					{details.hours}h endurance
				</Badge>
				<Badge variant="secondary">Drop-in Practice - Most laps wins</Badge>
				{#if wind}
					<Badge variant="outline" class="text-muted-foreground">
						{wind}
					</Badge>
				{/if}
				{#if event.status === 'upcoming' && event.scheduled_at}
					<Badge variant="outline" class="text-muted-foreground">
						Starts <DateTime value={event.scheduled_at} class="ml-1" />
					</Badge>
				{:else if event.started_at}
					<Badge variant="outline" class="text-muted-foreground">
						Started <DateTime value={event.started_at} class="ml-1" />
					</Badge>
				{/if}
				{#if event.status === 'finished' && event.finished_at}
					<Badge variant="outline" class="text-muted-foreground">
						Ended <DateTime value={event.finished_at} class="ml-1" />
					</Badge>
				{/if}
			</div>
		</div>
	</div>

	{#snippet highlight()}
		{#if event.status === 'live'}
			<RecordHighlight title="Time left" variant="cyan">
				<p class="text-right text-2xl font-bold whitespace-nowrap tabular-nums">
					{timeLeft ?? 'Finishing'}
				</p>
			</RecordHighlight>
		{:else if event.status === 'upcoming'}
			<RecordHighlight
				title={startsIn ? 'Starts in' : 'Duration'}
				variant="cyan"
			>
				<p class="text-right text-2xl font-bold whitespace-nowrap tabular-nums">
					{startsIn ?? `${details.hours}h`}
				</p>
			</RecordHighlight>
		{:else if leader}
			<RecordHighlight title="Winner" variant="yellow">
				<p class="truncate text-right text-xl font-bold">
					{leader.player.display_name}
				</p>
				<p class="text-right text-xs tabular-nums opacity-80">
					{plural(leader.laps_done, 'lap')}
				</p>
			</RecordHighlight>
		{/if}
	{/snippet}
</PageIdentity>

<div class="mx-auto w-full max-w-screen-2xl space-y-8 p-4 md:p-6">
	{#if event.status !== 'upcoming' || details.standings.length > 0}
		<DataSplit secondaryLabelledBy="endurance-activity-heading">
			<section aria-labelledby="endurance-standings-heading" class="space-y-4">
				<h2 id="endurance-standings-heading" class="racing-section-title">
					{event.status === 'finished' ? 'Final standings' : 'Live standings'}
				</h2>

				{#if details.standings.length > 0}
					<TableFrame appearance="data">
						<Table.Root
							aria-label={event.status === 'finished'
								? 'Final standings'
								: 'Live standings'}
						>
							<Table.Header>
								<Table.Row>
									<Table.Head class="whitespace-nowrap">Pos</Table.Head>
									<Table.Head class="w-full">Driver</Table.Head>
									<Table.Head class="hidden sm:table-cell">
										Main vehicle
									</Table.Head>
									<Table.Head class="text-right">Laps</Table.Head>
									<Table.Head class="hidden text-right lg:table-cell">
										Total time
									</Table.Head>
									<Table.Head class="hidden text-right md:table-cell">
										Best lap
									</Table.Head>
									<Table.Head class="text-right">Gap</Table.Head>
								</Table.Row>
							</Table.Header>
							<Table.Body>
								{#each details.standings as row (row.player.id)}
									{@const isFastest =
										fastestMs !== null && row.best_lap_ms === fastestMs}
									<Table.Row>
										<Table.Cell class="tabular-nums">
											<span class="min-w-8 text-muted-foreground">
												{finish(row.position)}
											</span>
										</Table.Cell>
										<Table.Cell class="max-w-0">
											<DriverCell player={row.player} />
										</Table.Cell>
										<Table.Cell
											class="hidden whitespace-normal sm:table-cell"
										>
											<div class="flex flex-wrap items-center gap-1.5">
												<span>{row.vehicle.vehicle.name}</span>
												{#if row.vehicle.class}
													<Badge variant="outline" class="text-xs">
														{row.vehicle.class}
													</Badge>
												{/if}
												<ZincVehicleBadges vehicle={row.vehicle} compact />
											</div>
										</Table.Cell>
										<Table.Cell class="text-right tabular-nums">
											{row.laps_done.toLocaleString()}
										</Table.Cell>
										<Table.Cell
											class="hidden text-right font-mono tabular-nums lg:table-cell"
										>
											{durationTime(row.total_time_ms)}
										</Table.Cell>
										<Table.Cell
											class={[
												'hidden text-right font-mono tabular-nums md:table-cell',
												isFastest &&
													'font-semibold text-purple-700 dark:text-purple-400',
											]}
											title={isFastest ? 'Fastest lap' : undefined}
										>
											{lapTime(row.best_lap_ms)}
											<span class="ml-1 text-xs text-muted-foreground">
												(L{row.best_lap_number})
											</span>
										</Table.Cell>
										<Table.Cell class="text-right font-mono tabular-nums">
											{gap(row)}
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					</TableFrame>
					<p class="text-sm text-muted-foreground">
						Ranked by total completed laps, then cumulative lap time.
						{#if event.status === 'live'}
							Updates automatically every 30 seconds.
						{/if}
					</p>
				{:else}
					<Empty title="No laps recorded yet">
						<p>
							Jump onto the ZINC server and complete a lap to appear on the
							leaderboard.
						</p>
					</Empty>
				{/if}
			</section>

			{#snippet secondary()}
				<div class="space-y-4">
					<div class="space-y-2">
						<h2 id="endurance-activity-heading" class="racing-section-title">
							Event activity
						</h2>
						<div class="flex flex-wrap items-center gap-1.5">
							<Badge variant="outline" class="gap-1.5 tabular-nums">
								<FlagIcon
									class="size-3.5 text-amber-700 dark:text-amber-300"
									aria-hidden="true"
								/>
								{plural(details.incidents.yellow_flags, 'yellow')}
							</Badge>
							<Badge variant="outline" class="gap-1.5 tabular-nums">
								<AlertTriangleIcon
									class="size-3.5 text-red-700 dark:text-red-400"
									aria-hidden="true"
								/>
								{plural(details.incidents.collisions, 'contact')}
							</Badge>
							{#if details.incidents.penalties > 0}
								<Badge variant="outline" class="gap-1.5 tabular-nums">
									<GavelIcon
										class="size-3.5 text-orange-700 dark:text-orange-400"
										aria-hidden="true"
									/>
									{plural(details.incidents.penalties, 'penalty', 'penalties')}
								</Badge>
							{/if}
							{#if details.incidents.object_hits > 0}
								<Badge
									variant="outline"
									class="tabular-nums text-muted-foreground"
								>
									{plural(details.incidents.object_hits, 'object hit')}
								</Badge>
							{/if}
						</div>
					</div>

					{#if details.recent_incidents.length > 0}
						<div class="space-y-2 border-t border-border pt-4">
							<h3 class="racing-tab text-muted-foreground">Recent incidents</h3>
							<ZincMomentsList moments={details.recent_incidents} />
						</div>
					{:else}
						<p class="text-sm text-muted-foreground">
							Clean running so far - no yellows or contacts recorded.
						</p>
					{/if}
				</div>
			{/snippet}
		</DataSplit>
	{/if}

	<section
		aria-labelledby="endurance-vehicles-heading"
		class="@container space-y-4"
	>
		<div
			class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between"
		>
			<div class="space-y-1">
				<h2 id="endurance-vehicles-heading" class="racing-section-title">
					Allowed vehicles
				</h2>
				<p class="text-sm text-muted-foreground">
					Come and go across stints in any permitted car. Your laps add up
					towards one overall total.
				</p>
			</div>

			{#if classes.length > 1}
				<ToggleGroup.Root
					type="single"
					value={selectedClass ?? ''}
					onValueChange={(value) => (selectedClass = value || null)}
					variant="outline"
					size="sm"
				>
					<ToggleGroup.Item value="">All classes</ToggleGroup.Item>
					{#each classes as cls (cls)}
						<ToggleGroup.Item value={cls}>{cls}</ToggleGroup.Item>
					{/each}
				</ToggleGroup.Root>
			{/if}
		</div>

		<div
			class="grid grid-cols-1 gap-3 @min-[560px]:grid-cols-3 @min-[1024px]:grid-cols-6"
		>
			{#each visibleVehicles as entry (entry.id)}
				<ZincVehicleCard {entry} showClass={classes.length > 0} />
			{/each}
		</div>
	</section>
</div>
