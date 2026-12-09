<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import DriverCell from './DriverCell.svelte';
	import type { ZincStanding } from '#lib/api.js';
	import SafetyRating from './SafetyRating.svelte';

	let {
		standings,
		compact = false,
	}: {
		standings: ZincStanding[];
		/** Points and wins only, for a narrow column. */
		compact?: boolean;
	} = $props();
	const extra = $derived(compact ? 'hidden' : 'hidden sm:table-cell');
</script>

<TableFrame appearance="data">
	<Table.Root aria-label="Standings">
		<Table.Header>
			<Table.Row>
				<Table.Head class="w-14">#</Table.Head>
				<Table.Head class="w-full">Driver</Table.Head>
				<Table.Head class="text-right">Points</Table.Head>
				<Table.Head
					class={[extra, 'text-right']}
					title="Safety Rating (0.00-4.99)"
				>
					SR
				</Table.Head>
				<Table.Head class="text-right">Wins</Table.Head>
				<Table.Head class={[extra, 'text-right']}>Podiums</Table.Head>
				<Table.Head class={[extra, 'text-right']}>Races</Table.Head>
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
					<Table.Cell
						class={[extra, 'text-right font-mono font-semibold tabular-nums']}
					>
						<SafetyRating value={standing.safety_rating} />
					</Table.Cell>
					<Table.Cell class="text-right tabular-nums">
						{standing.wins}
					</Table.Cell>
					<Table.Cell class={[extra, 'text-right tabular-nums']}>
						{standing.podiums}
					</Table.Cell>
					<Table.Cell
						class={[extra, 'text-right tabular-nums text-muted-foreground']}
					>
						{standing.races}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
