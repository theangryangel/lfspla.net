<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import DriverCell from './DriverCell.svelte';
	import type { ZincStanding } from '#lib/api.js';

	let { standings }: { standings: ZincStanding[] } = $props();
</script>

<TableFrame appearance="data">
	<Table.Root
		class="[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4"
		aria-label="Standings"
	>
		<Table.Header>
			<Table.Row>
				<Table.Head class="w-14">#</Table.Head>
				<Table.Head>Driver</Table.Head>
				<Table.Head class="text-right">Points</Table.Head>
				<Table.Head class="text-right">Wins</Table.Head>
				<Table.Head class="hidden text-right sm:table-cell">Podiums</Table.Head>
				<Table.Head class="hidden text-right sm:table-cell">Races</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each standings as standing (standing.player.id)}
				<Table.Row>
					<Table.Cell class="tabular-nums text-muted-foreground">
						{standing.position}
					</Table.Cell>
					<Table.Cell class="max-w-0">
						<DriverCell player={standing.player} />
					</Table.Cell>
					<Table.Cell class="text-right font-semibold tabular-nums">
						{standing.points.toLocaleString()}
					</Table.Cell>
					<Table.Cell class="text-right tabular-nums">
						{standing.wins}
					</Table.Cell>
					<Table.Cell class="hidden text-right tabular-nums sm:table-cell">
						{standing.podiums}
					</Table.Cell>
					<Table.Cell
						class="hidden text-right tabular-nums text-muted-foreground sm:table-cell"
					>
						{standing.races}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
