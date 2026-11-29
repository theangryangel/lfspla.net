<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import DriverCell from './DriverCell.svelte';
	import type { ZincRaceSummary } from '#lib/api.js';
	import { raceLength, venue } from '#lib/zinc.js';

	let { races }: { races: ZincRaceSummary[] } = $props();
</script>

<TableFrame appearance="data">
	<Table.Root
		class="[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4"
		aria-label="Races"
	>
		<Table.Header>
			<Table.Row>
				<Table.Head>Race</Table.Head>
				<Table.Head class="hidden md:table-cell">Length</Table.Head>
				<Table.Head>Winner</Table.Head>
				<Table.Head class="hidden text-right sm:table-cell">Drivers</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each races as race (race.id)}
				<Table.Row>
					<Table.Cell class="max-w-0 whitespace-normal py-3">
						<a href="/zinc/races/{race.id}" class="group block min-w-0">
							<span class="block truncate font-semibold group-hover:underline">
								{venue(race)}
							</span>
							<DateTime
								value={race.started_at}
								class="block text-sm text-muted-foreground"
							/>
						</a>
					</Table.Cell>
					<Table.Cell class="hidden text-muted-foreground md:table-cell">
						{raceLength(race.length)}
					</Table.Cell>
					<Table.Cell class="max-w-0">
						{#if race.winner}
							<DriverCell player={race.winner.player} />
							<span class="block truncate text-sm text-muted-foreground">
								{race.winner.vehicle.name}
							</span>
						{:else}<span class="text-muted-foreground">-</span>{/if}
					</Table.Cell>
					<Table.Cell class="hidden text-right tabular-nums sm:table-cell">
						{race.drivers}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
