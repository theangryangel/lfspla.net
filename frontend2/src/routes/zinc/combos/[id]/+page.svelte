<script lang="ts">
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import CheckIcon from '@lucide/svelte/icons/check';
	import LockIcon from '@lucide/svelte/icons/lock';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import type { ZincFastestLap } from '#lib/api.js';
	import { lapTime } from '#lib/format.js';
	import {
		handicapLabels,
		raceLength,
		rotationWeightLabel,
		safetyRating,
		zincLoanerVehicleIds,
		zincVehicleAvailable,
		safetyModeLabel,
		startOrderLabel,
		windLabel,
	} from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let selectedClass = $state<string | null>(null);

	const myDriver = $derived(data.zincMyDriver);
	const loanerIds = $derived(
		myDriver != null
			? zincLoanerVehicleIds(
					data.combo.vehicles,
					myDriver,
					data.combo.min_safety_rating,
				)
			: new Set<string>(),
	);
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
		const map = new Map<string, ZincFastestLap>();
		for (const lap of data.fastestLaps) {
			if (lap.zinc_vehicle_id) map.set(lap.zinc_vehicle_id, lap);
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
	<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
		<div>
			<a
				href="/zinc/combos"
				class="inline-flex items-center gap-1.5 text-sm text-muted-foreground transition-colors hover:text-foreground"
			>
				<ArrowLeftIcon class="size-4" aria-hidden="true" />
				Back to venues
			</a>
		</div>

		<section
			aria-label="Combo details"
			class="grid gap-5 rounded-md border border-border bg-card p-4 md:grid-cols-[16rem_minmax(0,1fr)] md:p-5"
		>
			<div class="overflow-hidden rounded-sm border border-border">
				<Thumbnail
					src={data.combo.circuit.track.image?.url ??
						data.combo.circuit.track.outline?.url}
				/>
			</div>
			<div class="flex min-w-0 flex-col justify-between gap-4">
				<div class="space-y-1">
					<div class="flex flex-wrap items-baseline gap-x-2.5 gap-y-1">
						<h1 class="racing-page-title">{data.combo.circuit.name}</h1>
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
								by <span class="text-foreground">{data.combo.circuit.author}</span>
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
					{#if data.combo.min_safety_rating != null}
						<Badge variant="outline">
							Minimum SR {safetyRating(data.combo.min_safety_rating)}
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
								? 'border-border bg-muted/50 text-muted-foreground'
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
			</div>
			{#if myDriver && data.combo.min_safety_rating != null && myDriver.safetyRating < data.combo.min_safety_rating}
				<p class="text-sm text-muted-foreground md:col-span-2">
					You need SR {safetyRating(data.combo.min_safety_rating)} to join this venue.
					Your current SR is {safetyRating(myDriver.safetyRating)}.
				</p>
			{/if}
		</section>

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
								<Table.Head class="hidden lg:table-cell">Unlock</Table.Head>
								<Table.Head class="text-right">Fastest lap</Table.Head>
								<Table.Head class="w-1/3">Driver</Table.Head>
								<Table.Head class="hidden md:table-cell">Set</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each visibleVehicles as item (item.id)}
								{@const handicaps = handicapLabels(item)}
								{@const unlocked =
									myDriver != null &&
									zincVehicleAvailable(
										item,
										myDriver,
										data.combo.min_safety_rating,
									)}
								{@const loaner = !unlocked && loanerIds.has(item.id)}
								{@const locked = myDriver != null && !unlocked && !loaner}
								{@const lap = fastestByVehicle.get(item.id)}
								{@const isFastest =
									lap != null && lap.best_lap_ms === fastestVisibleMs}
								<Table.Row class={locked ? 'opacity-70' : undefined}>
									<Table.Cell class="py-3 whitespace-normal">
										<div class="flex flex-wrap items-center gap-1.5">
											{#if locked}
												<LockIcon
													class="size-3.5 shrink-0 text-muted-foreground"
													aria-hidden="true"
												/>
											{/if}
											<span class="font-semibold text-foreground">
												{item.name}
											</span>
											{#if loaner}
												<Badge
													variant="outline"
													class="border-emerald-500/40 bg-emerald-500/10 text-[10px] text-emerald-800 dark:border-emerald-400/40 dark:bg-emerald-400/10 dark:text-emerald-200"
												>
													Loaner
												</Badge>
											{/if}
											{#if item.min_safety_rating != null}
												<span class="text-xs text-muted-foreground">
													Minimum SR {safetyRating(item.min_safety_rating)}
												</span>
											{/if}
											{#if item.name !== item.vehicle.name}
												<span class="font-mono text-xs text-muted-foreground">
													{item.vehicle.code}
												</span>
											{/if}
											{#each handicaps as label (label)}
												<span
													class="rounded-xs bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-800 dark:bg-amber-400/15 dark:text-amber-200"
												>
													{label}
												</span>
											{/each}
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
										class="hidden whitespace-nowrap text-xs lg:table-cell"
									>
										<span
											class={[
												'inline-flex items-center gap-1 font-mono',
												unlocked
													? 'text-amber-700 dark:text-brand-yellow'
													: 'text-muted-foreground',
											]}
										>
											{#if unlocked}
												<CheckIcon class="size-3" aria-hidden="true" />
											{/if}
											{item.points_required === 0
												? 'Starter'
												: `${item.points_required} pts`}
											{#if loaner}
												<span
													class="text-emerald-700 dark:text-emerald-400"
												>
													(loaner)
												</span>
											{/if}
										</span>
									</Table.Cell>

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
