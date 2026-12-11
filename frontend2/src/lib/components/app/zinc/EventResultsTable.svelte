<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import DriverCell from './DriverCell.svelte';
	import type { EventKind, ZincEventResult } from '#lib/api.js';
	import { delta, lapTime } from '#lib/format.js';

	let { kind, results }: { kind: EventKind; results: ZincEventResult[] } =
		$props();
</script>

<TableFrame appearance="data">
	<Table.Root aria-label="Event results">
		<Table.Header>
			<Table.Row>
				<Table.Head>Pos</Table.Head>
				<Table.Head class="w-full">Driver</Table.Head>
				{#if kind === 'shortcut'}
					<Table.Head>Vehicle</Table.Head>
					<Table.Head class="text-right whitespace-nowrap">
						Best time
					</Table.Head>
					<Table.Head class="text-right">Attempts</Table.Head>
				{:else if kind === 'precision'}
					<Table.Head class="text-right">Target</Table.Head>
					<Table.Head class="text-right">Actual</Table.Head>
					<Table.Head class="text-right">Error</Table.Head>
					<Table.Head class="text-right">Rounds</Table.Head>
				{/if}
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each results as row (row.player.id)}
				<Table.Row>
					<Table.Cell class="tabular-nums text-muted-foreground">
						P{row.position}
					</Table.Cell>
					<Table.Cell class="max-w-0">
						<DriverCell player={row.player} />
					</Table.Cell>
					{#if row.data.kind === 'shortcut'}
						<Table.Cell>{row.data.vehicle}</Table.Cell>
						<Table.Cell class="text-right font-mono tabular-nums">
							{lapTime(row.data.best_time_ms)}
						</Table.Cell>
						<Table.Cell class="text-right tabular-nums">
							{row.data.attempts}
						</Table.Cell>
					{:else if row.data.kind === 'precision'}
						<Table.Cell class="text-right font-mono tabular-nums">
							{lapTime(row.data.target_ms)}
						</Table.Cell>
						<Table.Cell class="text-right font-mono tabular-nums">
							{lapTime(row.data.elapsed_ms)}
						</Table.Cell>
						<Table.Cell class="text-right font-mono tabular-nums">
							{delta(row.data.elapsed_ms - row.data.target_ms)}
						</Table.Cell>
						<Table.Cell class="text-right tabular-nums">
							{row.data.rounds_completed}
						</Table.Cell>
					{/if}
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
