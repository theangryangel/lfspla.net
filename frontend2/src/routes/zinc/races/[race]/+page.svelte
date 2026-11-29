<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { delta, lapTime } from '#lib/format.js';
	import { finish, raceLength, venue } from '#lib/zinc.js';
	import type { ZincRaceResult } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const winner = $derived(data.results.find((r) => r.finish_position === 1));
	const fastest = $derived(
		Math.min(
			...data.results.flatMap((r) =>
				r.best_lap_ms === null ? [] : [r.best_lap_ms],
			),
		),
	);

	/** The winner's time; everyone else's gap, or how many laps down. */
	function result(row: ZincRaceResult): string {
		if (row.status === 'dnf') return 'DNF';
		if (row === winner || !winner) return lapTime(row.race_time_ms);
		const down = winner.laps_done - row.laps_done;
		if (down > 0) return `+${down} ${down === 1 ? 'lap' : 'laps'}`;
		if (row.race_time_ms === null || winner.race_time_ms === null) return '-';
		return delta(row.race_time_ms - winner.race_time_ms);
	}
</script>

<svelte:head><title>{venue(data.race)} | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader />
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<div class="space-y-1">
			<h1 class="racing-page-title">{venue(data.race)}</h1>
			<p class="text-sm text-white/70">
				<DateTime value={data.race.started_at} /> · {raceLength(
					data.race.length,
				)}
				· {data.race.drivers}
				{data.race.drivers === 1 ? 'driver' : 'drivers'}
			</p>
		</div>
		<TableFrame appearance="data">
			<Table.Root
				class="[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4"
				aria-label="Results"
			>
				<Table.Header>
					<Table.Row>
						<Table.Head class="w-14">Pos</Table.Head>
						<Table.Head>Driver</Table.Head>
						<Table.Head class="hidden sm:table-cell">Car</Table.Head>
						<Table.Head class="text-right">Result</Table.Head>
						<Table.Head class="hidden text-right md:table-cell">
							Best lap
						</Table.Head>
						<Table.Head class="hidden text-right lg:table-cell">
							Laps
						</Table.Head>
						<Table.Head class="hidden text-right lg:table-cell">
							Grid
						</Table.Head>
						<Table.Head class="text-right">Points</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each data.results as row (row.player.id)}
						<Table.Row>
							<Table.Cell class="tabular-nums text-muted-foreground">
								{finish(row.finish_position)}
							</Table.Cell>
							<Table.Cell class="max-w-0">
								<DriverCell player={row.player} />
							</Table.Cell>
							<Table.Cell class="hidden sm:table-cell">
								{row.vehicle.name}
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
									? 'Fastest lap of the race'
									: undefined}
							>
								{lapTime(row.best_lap_ms)}
							</Table.Cell>
							<Table.Cell class="hidden text-right tabular-nums lg:table-cell">
								{row.laps_done}
							</Table.Cell>
							<Table.Cell
								class="hidden text-right tabular-nums text-muted-foreground lg:table-cell"
							>
								{row.grid_position ?? '-'}
							</Table.Cell>
							<Table.Cell class="text-right tabular-nums">
								{row.points}
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</TableFrame>
		<p class="text-sm text-muted-foreground">
			Best laps are race laps as LFS timed them, not validated like hotlaps. The
			fastest of the race is highlighted.
		</p>
	</div>
</main>
