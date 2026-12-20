<script lang="ts">
	import { navigating } from '$app/state';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { ZincCatalogueVehicle } from '#lib/api.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import { lapTime } from '#lib/format.js';
	import { setQuery } from '#lib/query.js';
	import {
		driverHref,
		raceLength,
		rotationWeightLabel,
		safetyModeLabel,
		startOrderLabel,
		windLabel,
	} from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const loading = $derived(navigating.to?.url.pathname === '/zinc/combos');
	const hasFilters = $derived(Object.values(data.filters).some(Boolean));

	function distinctClasses(vehicles: ZincCatalogueVehicle[]): string[] {
		const seen = new Set<string>();
		for (const item of vehicles) {
			if (item.class) seen.add(item.class);
		}
		return [...seen];
	}

	const locationOptions = $derived(
		[...data.locations]
			.sort((a, b) => a.name.localeCompare(b.name))
			.map((loc) => ({ value: loc.code, label: loc.name })),
	);

	const classOptions = $derived(
		data.classes.map((cls) => ({ value: cls.name, label: cls.name })),
	);

	const vehicleOptions = $derived.by(() => {
		const byCode = new Map<string, string>();
		for (const cls of data.classes) {
			for (const v of cls.vehicles) {
				const code = v.vehicle.code;
				if (!byCode.has(code)) {
					const label =
						v.vehicle.name !== code ? `${v.vehicle.name} (${code})` : code;
					byCode.set(code, label);
				}
			}
		}
		return [...byCode.entries()]
			.map(([value, label]) => ({ value, label }))
			.sort((a, b) => a.label.localeCompare(b.label));
	});

	const definitions = $derived<FilterDefinition[]>([
		{
			key: 'q',
			label: 'Name',
			placeholder: 'Circuit, track code, or layout',
		},
		{
			key: 'location',
			label: 'Location',
			options: locationOptions,
		},
		{
			key: 'class',
			label: 'Class',
			options: classOptions,
		},
		{
			key: 'vehicle',
			label: 'Vehicle',
			options: vehicleOptions,
		},
	]);

	const hasAnyFastestLap = $derived(
		data.combos.items.some((combo) => combo.fastest_lap != null),
	);
</script>

<svelte:head><title>Venues | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Venues" />
	<ZincSeriesBar />
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<div class="space-y-1">
			<h2 class="racing-section-title">Venues</h2>
			<p class="max-w-2xl text-sm text-muted-foreground">
				Every enabled circuit and vehicle combination currently in the ZINC
				server pool. Select a venue for eligible cars, restrictions, and per-car
				fastest laps.
			</p>
		</div>

		<FilterBar
			filters={data.filters}
			{loading}
			{definitions}
			label="Venue filters"
			onApply={(values) => setQuery({ ...values, page: '' })}
		/>

		<section aria-label="Venues" aria-busy={loading} class="space-y-3">
			{#if !data.combos.items.length}
				{#if data.combos.pagination.total_items > 0}
					<Empty title="No venues on this page">
						<p>Choose an earlier page.</p>
					</Empty>
				{:else if hasFilters}
					<Empty title="No matching venues">
						<p>Try a different location, name, class, or vehicle.</p>
						<a
							href="/zinc/combos"
							class="text-primary underline underline-offset-4"
						>
							Clear filters
						</a>
					</Empty>
				{:else}
					<Empty title="No venues configured">
						<p>No active ZINC venues have been seeded yet.</p>
					</Empty>
				{/if}
			{:else}
				<TableFrame appearance="data">
					<Table.Root aria-label="Venues">
						<Table.Header>
							<Table.Row>
								<Table.Head class="w-2/5">Circuit</Table.Head>
								<Table.Head class="hidden sm:table-cell">Vehicles</Table.Head>
								<Table.Head class="hidden lg:table-cell">Format</Table.Head>
								<Table.Head class="hidden text-right md:table-cell">
									Weight
								</Table.Head>
								<Table.Head class="text-right">Fastest lap</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each data.combos.items as combo (combo.id)}
							{@const classes = distinctClasses(combo.vehicles)}
							{@const wind = windLabel(combo.wind)}
							{@const safetyLabel = safetyModeLabel(combo.safety_mode)}
							<Table.Row>
								<Table.Cell class="max-w-0 py-3 whitespace-normal">
									<a
										href="/zinc/combos/{encodeURIComponent(combo.id)}"
										class="group flex items-center gap-3 min-w-0"
									>
										<div
											class="hidden w-16 shrink-0 overflow-hidden rounded-xs border border-border sm:block"
										>
											<Thumbnail
												src={combo.circuit.track.image?.url ??
													combo.circuit.track.outline?.url}
											/>
										</div>
										<div class="min-w-0">
											<div class="flex flex-wrap items-baseline gap-x-2">
												<span
													class="truncate font-semibold text-foreground group-hover:underline"
												>
													{combo.circuit.name}
												</span>
												<span class="font-mono text-muted-foreground">
													{combo.circuit.track.code}
												</span>
											</div>
											<p class="truncate text-muted-foreground">
												{combo.circuit.track.location.name}
												{#if combo.circuit.layout}
													- <span class="font-mono text-foreground/80">
														{combo.circuit.layout}
													</span>
												{/if}
												{#if combo.circuit.author}
													<span> by {combo.circuit.author}</span>
												{/if}
											</p>
										</div>
									</a>
								</Table.Cell>

								<Table.Cell class="hidden py-3 whitespace-normal sm:table-cell">
									<div class="flex flex-wrap items-center gap-1.5">
										{#each classes as cls (cls)}
											<Badge
												variant="outline"
												class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/35 dark:bg-brand-yellow/10 dark:text-brand-yellow"
											>
												{cls}
											</Badge>
										{/each}
										<span class="text-muted-foreground">
											{combo.vehicles.length}
											{combo.vehicles.length === 1 ? 'car' : 'cars'}
										</span>
									</div>
								</Table.Cell>

								<Table.Cell class="hidden py-3 whitespace-normal lg:table-cell">
									<div class="flex flex-wrap items-center gap-1.5">
										<Badge
											variant="outline"
											class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
										>
											{raceLength(combo.length)}
										</Badge>
										{#if combo.races > 1}
											<Badge variant="secondary">
												{combo.races} races
											</Badge>
										{/if}
										<Badge variant="secondary">
											{startOrderLabel(combo.start_order)}
										</Badge>
										{#if combo.must_pit}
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
										{#if safetyLabel}
											<Badge
												variant="outline"
												class={combo.safety_mode === 'suspended'
													? 'border-red-500/40 bg-red-500/10 text-red-800 dark:border-red-400/40 dark:bg-red-400/10 dark:text-red-200'
													: 'border-sky-500/40 bg-sky-500/10 text-sky-800 dark:border-sky-400/40 dark:bg-sky-400/10 dark:text-sky-200'}
											>
												{safetyLabel}
											</Badge>
										{/if}
										{#if combo.min_players != null}
											<Badge variant="outline" class="text-muted-foreground">
												Min {combo.min_players}
												{combo.min_players === 1 ? 'player' : 'players'}
											</Badge>
										{/if}
									</div>
								</Table.Cell>

								<Table.Cell
									class="hidden py-3 text-right whitespace-nowrap tabular-nums md:table-cell"
								>
									{#if combo.weight <= 0}
										<Badge variant="outline">
											{rotationWeightLabel(combo.weight)}
										</Badge>
									{:else}
										<span class="font-mono">
											{rotationWeightLabel(combo.weight)}
										</span>
									{/if}
								</Table.Cell>

								<Table.Cell class="py-3 text-right whitespace-nowrap">
									{#if combo.fastest_lap}
										<div class="flex flex-col items-end gap-0.5">
											<a
												href="/zinc/races/{combo.fastest_lap.race_id}"
												class="font-mono font-semibold tabular-nums hover:underline"
											>
												{lapTime(combo.fastest_lap.best_lap_ms)}
											</a>
											<div
												class="flex items-center justify-end gap-1.5 text-muted-foreground"
											>
												<span>{combo.fastest_lap.vehicle.name}</span>
												<span>-</span>
												<a
													href={driverHref(
														combo.fastest_lap.player.lfs_username,
													)}
													class="text-foreground/80 hover:underline"
												>
													{combo.fastest_lap.player.display_name}
												</a>
											</div>
										</div>
									{:else}
										<span class="text-muted-foreground">-</span>
									{/if}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
					</Table.Root>
				</TableFrame>
			{/if}

			<PaginationControls pagination={data.combos.pagination} label="venues" />

			{#if hasAnyFastestLap}
				<p class="text-sm text-muted-foreground">
					Fastest laps are race laps as LFS timed them, not validated like
					hotlaps.
				</p>
			{/if}
		</section>
	</div>
</main>
