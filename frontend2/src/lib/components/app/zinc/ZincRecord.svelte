<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { ZincDriverResponse, ZincTotals } from '#lib/api.js';
	import { finish, venue } from '#lib/zinc.js';

	let { record, totals }: { record: ZincDriverResponse; totals: ZincTotals } =
		$props();

	const figures = $derived([
		{ label: 'Position', value: `#${totals.position}` },
		{ label: 'Points', value: totals.points.toLocaleString() },
		{ label: 'Races', value: totals.races.toLocaleString() },
		{ label: 'Wins', value: totals.wins.toLocaleString() },
		{ label: 'Podiums', value: totals.podiums.toLocaleString() },
		{ label: 'Best finish', value: finish(totals.best_finish) },
	]);
	const incidents = $derived([
		{ label: 'Yellow flags', value: record.incidents.yellow_flags },
		{ label: 'Blue flags', value: record.incidents.blue_flags },
		{ label: 'Contact', value: record.incidents.collisions },
		{ label: 'Objects hit', value: record.incidents.object_hits },
		{ label: 'Penalties', value: record.incidents.penalties },
		{ label: 'Teleports to pits', value: record.incidents.teleports_to_pits },
	]);
</script>

<section aria-labelledby="zinc-record" class="space-y-4">
	<div class="flex items-baseline justify-between gap-3">
		<h2 id="zinc-record" class="racing-section-title">ZINC record</h2>
		<a
			href="/zinc/races?player={encodeURIComponent(record.player.lfs_username)}"
			class="text-sm text-primary underline-offset-4 hover:underline"
		>
			All their races
		</a>
	</div>
	<dl class="grid grid-cols-3 gap-px border bg-border sm:grid-cols-6">
		{#each figures as figure (figure.label)}
			<div class="bg-background p-3">
				<dt class="text-xs text-muted-foreground">{figure.label}</dt>
				<dd class="text-lg font-semibold tabular-nums">{figure.value}</dd>
			</div>
		{/each}
	</dl>
	<dl
		class="flex flex-wrap gap-x-6 gap-y-1 text-sm text-muted-foreground"
		aria-label="Incidents"
		title="Contact counts against both drivers: LFS doesn't say whose fault it was."
	>
		{#each incidents as incident (incident.label)}
			<div class="flex gap-1.5">
				<dt>{incident.label}</dt>
				<dd class="font-medium tabular-nums text-foreground">
					{incident.value}
				</dd>
			</div>
		{/each}
	</dl>
	{#if record.recent_races.length}
		<TableFrame appearance="data">
			<Table.Root
				class="[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4"
				aria-label="Recent ZINC races"
			>
				<Table.Header>
					<Table.Row>
						<Table.Head>Race</Table.Head>
						<Table.Head class="hidden sm:table-cell">Car</Table.Head>
						<Table.Head class="text-right">Finish</Table.Head>
						<Table.Head class="text-right">Points</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each record.recent_races as race (race.race_id)}
						<Table.Row>
							<Table.Cell class="max-w-0">
								<a
									href="/zinc/races/{race.race_id}"
									class="group block min-w-0"
								>
									<span
										class="block truncate font-medium group-hover:underline"
									>
										{venue(race)}
									</span>
									<DateTime
										value={race.started_at}
										class="block text-sm text-muted-foreground"
									/>
								</a>
							</Table.Cell>
							<Table.Cell class="hidden sm:table-cell">
								{race.vehicle.name}
							</Table.Cell>
							<Table.Cell class="text-right tabular-nums">
								{finish(race.finish_position)}
								<span class="text-muted-foreground">/ {race.drivers}</span>
							</Table.Cell>
							<Table.Cell class="text-right tabular-nums">
								{race.points}
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</TableFrame>
	{/if}
</section>
