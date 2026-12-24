<script lang="ts">
	import ClockIcon from '@lucide/svelte/icons/clock';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import ZincVehicleBadges from '#lib/components/app/zinc/ZincVehicleBadges.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import type { ZincFastestLap } from '#lib/api.js';
	import { lapTime } from '#lib/format.js';
	import {
		raceLength,
		rotationWeightLabel,
		safetyModeLabel,
		startOrderLabel,
		timeSettingLabel,
		windLabel,
	} from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let selectedClass = $state<string | null>(null);

	const wind = $derived(windLabel(data.combo.wind));
	const safetyLabel = $derived(safetyModeLabel(data.combo.safety_mode));

	const classes = $derived.by(() => {
		const seen = new Set<string>();
		for (const item of data.combo.vehicles) {
			if (item.class) seen.add(item.class);
		}
		return [...seen];
	});

	const hasClasses = $derived(classes.length > 0);

	const fastestByVehicle = $derived.by(() => {
		const map = new Map<number, ZincFastestLap>();
		for (const lap of data.fastestLaps) {
			if (lap.zinc_vehicle_id !== null) map.set(lap.zinc_vehicle_id, lap);
		}
		return map;
	});

	const visibleVehicles = $derived(
		selectedClass
			? data.combo.vehicles.filter((v) => v.class === selectedClass)
			: data.combo.vehicles,
	);

	const fastestVisibleMs = $derived.by(() => {
		let best: number | null = null;
		for (const vehicle of visibleVehicles) {
			const lap = fastestByVehicle.get(vehicle.id);
			if (lap && (best === null || lap.best_lap_ms < best)) {
				best = lap.best_lap_ms;
			}
		}
		return best;
	});
</script>

<svelte:head>
	<title>{data.combo.circuit.name} | Venues | ZINC | lfspla.net</title>
</svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title={data.combo.circuit.name} />
	<ZincSeriesBar />
	<PageIdentity label="Venue details">
		<div class="flex flex-col items-start gap-4 py-2 sm:flex-row sm:gap-6">
			<Thumbnail
				src={data.combo.circuit.track.image?.url ??
					data.combo.circuit.track.outline?.url}
				fit="cover"
				class="w-32 shrink-0 rounded-md sm:w-40"
			/>
			<div class="min-w-0 flex-1 space-y-3">
				<div class="space-y-1">
					<div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
						<BackLink href="/zinc/combos" label="venues" />
						<h1 class="racing-page-title min-w-0 break-words">
							{data.combo.circuit.name}
						</h1>
						<span class="font-mono text-sm text-muted-foreground">
							{data.combo.circuit.track.code}
						</span>
					</div>
					<p class="text-sm text-muted-foreground">
						{data.combo.circuit.track.location.name}
						{#if data.combo.circuit.layout}
							- Layout <span class="font-mono text-foreground">
								{data.combo.circuit.layout}
							</span>
						{/if}
						{#if data.combo.circuit.author}
							<span>
								by <span class="text-foreground">
									{data.combo.circuit.author}
								</span>
							</span>
						{/if}
					</p>
				</div>

				<div class="flex flex-wrap items-center gap-2">
					<Badge
						variant="outline"
						class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
					>
						{raceLength(data.combo.length)}
					</Badge>
					{#if data.combo.races > 1}
						<Badge variant="secondary">{data.combo.races} races</Badge>
					{/if}
					<Badge variant="secondary">
						{startOrderLabel(data.combo.start_order)}
					</Badge>
					{#if data.combo.must_pit}
						<Badge
							variant="outline"
							class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-amber-400/40 dark:bg-amber-400/10 dark:text-amber-200"
						>
							Must pit
						</Badge>
					{/if}
					{#if wind}
						<Badge variant="outline" class="text-muted-foreground">
							{wind}
						</Badge>
					{/if}
					{#if data.combo.min_players != null}
						<Badge variant="outline">
							Min {data.combo.min_players}
							{data.combo.min_players === 1 ? 'player' : 'players'}
						</Badge>
					{/if}
					{#if safetyLabel}
						<Badge
							variant="outline"
							class={data.combo.safety_mode === 'suspended'
								? 'border-red-500/40 bg-red-500/10 text-red-800 dark:border-red-400/40 dark:bg-red-400/10 dark:text-red-200'
								: 'border-sky-500/40 bg-sky-500/10 text-sky-800 dark:border-sky-400/40 dark:bg-sky-400/10 dark:text-sky-200'}
						>
							{safetyLabel}
						</Badge>
					{/if}
					<Badge
						variant="outline"
						class="border-border bg-muted/50 text-muted-foreground"
					>
						{data.combo.weight <= 0
							? rotationWeightLabel(data.combo.weight)
							: `Weight ${rotationWeightLabel(data.combo.weight)}`}
					</Badge>
				</div>

				{#if data.combo.times.length > 0}
					<div class="flex flex-wrap items-center gap-1.5">
						<span
							class="inline-flex items-center gap-1 text-xs font-medium text-muted-foreground"
						>
							<ClockIcon class="size-3.5" aria-hidden="true" />
							{data.combo.times.length === 1 ? 'Time of day' : 'Times of day'}
						</span>
						{#each data.combo.times as time, index (index)}
							<Badge
								variant="outline"
								class="font-mono text-xs text-muted-foreground"
							>
								{timeSettingLabel(time)}
							</Badge>
						{/each}
					</div>
				{/if}
			</div>
		</div>
	</PageIdentity>

	<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
		<section aria-labelledby="combo-vehicles-heading" class="space-y-4">
			<div
				class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between"
			>
				<div class="space-y-1">
					<h2 id="combo-vehicles-heading" class="racing-section-title">
						Allowed vehicles &amp; fastest laps
					</h2>
					<p class="text-sm text-muted-foreground">
						Race laps as LFS timed them on this circuit. Unlike hotlaps, they
						aren't validated.
					</p>
				</div>

				{#if classes.length > 1}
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
						<ToggleGroup.Item value="__all__">All classes</ToggleGroup.Item>
						{#each classes as cls (cls)}
							<ToggleGroup.Item value={cls}>{cls}</ToggleGroup.Item>
						{/each}
					</ToggleGroup.Root>
				{/if}
			</div>

			{#if !visibleVehicles.length}
				<Empty title="No vehicles configured" />
			{:else}
				<TableFrame appearance="data">
					<Table.Root aria-label="Allowed vehicles and fastest laps">
						<Table.Header>
							<Table.Row>
								<Table.Head class="w-1/3">Vehicle</Table.Head>
								{#if hasClasses}
									<Table.Head class="hidden sm:table-cell">Class</Table.Head>
								{/if}
								<Table.Head class="text-right">Fastest lap</Table.Head>
								<Table.Head class="w-1/3">Driver</Table.Head>
								<Table.Head class="hidden md:table-cell">Set</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each visibleVehicles as item (item.id)}
								{@const lap = fastestByVehicle.get(item.id)}
								{@const isFastest =
									lap != null && lap.best_lap_ms === fastestVisibleMs}
								<Table.Row>
									<Table.Cell class="py-3 whitespace-normal">
										<div class="flex flex-wrap items-center gap-1.5">
											<span class="font-semibold text-foreground">
												{item.vehicle.name}
											</span>
											<ZincVehicleBadges vehicle={item} compact />
										</div>
									</Table.Cell>

									{#if hasClasses}
										<Table.Cell class="hidden whitespace-nowrap sm:table-cell">
											{#if item.class}
												<Badge
													variant="outline"
													class="border-amber-500/40 bg-amber-500/10 text-[11px] text-amber-800 dark:border-brand-yellow/35 dark:bg-brand-yellow/10 dark:text-brand-yellow"
												>
													{item.class}
												</Badge>
											{:else}
												<span class="text-muted-foreground">-</span>
											{/if}
										</Table.Cell>
									{/if}

									<Table.Cell
										class={[
											'text-right font-mono tabular-nums whitespace-nowrap',
											isFastest &&
												'font-semibold text-purple-700 dark:text-purple-400',
										]}
										title={isFastest ? 'Fastest lap' : undefined}
									>
										{#if lap}
											<a
												href="/zinc/races/{lap.race_id}"
												class="hover:underline"
											>
												{lapTime(lap.best_lap_ms)}
											</a>
										{:else}
											<span class="text-muted-foreground">-</span>
										{/if}
									</Table.Cell>

									<Table.Cell class="max-w-0">
										{#if lap}
											<DriverCell player={lap.player} />
										{:else}
											<span class="text-muted-foreground">-</span>
										{/if}
									</Table.Cell>

									<Table.Cell
										class="hidden whitespace-nowrap text-muted-foreground md:table-cell"
									>
										{#if lap}
											<DateTime value={lap.set_at} format="date" />
										{:else}
											-
										{/if}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</TableFrame>
			{/if}
		</section>
	</div>
</main>
