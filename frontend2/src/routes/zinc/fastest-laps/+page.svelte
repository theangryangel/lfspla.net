<script lang="ts">
	import { navigating } from '$app/state';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { lapTime } from '#lib/format.js';
	import { venue } from '#lib/zinc.js';
	import { setQuery } from '#lib/query.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const loading = $derived(
		navigating.to?.url.pathname === '/zinc/fastest-laps',
	);
	const definitions: FilterDefinition[] = [
		{ key: 'track', label: 'Track', placeholder: 'Track code, e.g. BL1' },
	];
</script>

<svelte:head><title>Fastest laps | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Fastest laps">
		The quickest race lap on each track, layout and car.
	</ZincHeader>
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<FilterBar
			filters={data.filters}
			{loading}
			{definitions}
			label="Fastest lap filters"
			onApply={(values) => setQuery(values)}
		/>
		<p class="text-sm text-muted-foreground">
			Race laps as LFS timed them. Unlike hotlaps, they aren't validated.
		</p>
		{#if data.laps.length}
			<TableFrame appearance="data">
				<Table.Root
					class="[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4"
					aria-label="Fastest laps"
				>
					<Table.Header>
						<Table.Row>
							<Table.Head>Track</Table.Head>
							<Table.Head>Car</Table.Head>
							<Table.Head class="text-right">Lap</Table.Head>
							<Table.Head>Driver</Table.Head>
							<Table.Head class="hidden md:table-cell">Set</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each data.laps as lap (`${lap.track.code}/${lap.layout ?? ''}/${lap.vehicle.code}`)}
							<Table.Row>
								<Table.Cell class="font-semibold">{venue(lap)}</Table.Cell>
								<Table.Cell>{lap.vehicle.name}</Table.Cell>
								<Table.Cell class="text-right font-mono tabular-nums">
									<a href="/zinc/races/{lap.race_id}" class="hover:underline">
										{lapTime(lap.best_lap_ms)}
									</a>
								</Table.Cell>
								<Table.Cell class="max-w-0">
									<DriverCell player={lap.player} />
								</Table.Cell>
								<Table.Cell class="hidden text-muted-foreground md:table-cell">
									<DateTime value={lap.set_at} format="date" />
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</TableFrame>
		{:else if data.filters.track}
			<Empty title="No laps on that track">
				<a
					href="/zinc/fastest-laps"
					class="text-primary underline underline-offset-4"
				>
					Show every track
				</a>
			</Empty>
		{:else}
			<Empty title="No laps yet" />
		{/if}
	</div>
</main>
