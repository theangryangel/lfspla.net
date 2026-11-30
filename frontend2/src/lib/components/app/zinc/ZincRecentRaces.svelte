<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { ZincDriverRace } from '#lib/api.js';
	import { finish, safetyDelta, safetyDeltaClass, venue } from '#lib/zinc.js';

	/** One driver's latest races: where, in what, and how they finished. */
	let { races }: { races: ZincDriverRace[] } = $props();
</script>

<TableFrame appearance="data">
	<Table.Root
		aria-label="Recent ZINC races"
	>
		<Table.Header>
			<Table.Row>
				<Table.Head class="w-full">Race</Table.Head>
				<Table.Head class="hidden sm:table-cell">Date</Table.Head>
				<Table.Head class="hidden text-right sm:table-cell">SR</Table.Head>
				<Table.Head class="text-right">Finish</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each races as race (race.race_id)}
				<Table.Row>
					<Table.Cell class="max-w-0 py-3">
						<a href="/zinc/races/{race.race_id}" class="group block min-w-0">
							<span class="block truncate font-medium group-hover:underline">
								{venue(race)}
							</span>
							<span class="block truncate text-sm text-muted-foreground">
								{race.vehicle.name}
							</span>
						</a>
					</Table.Cell>
					<Table.Cell
						class="hidden whitespace-nowrap text-muted-foreground sm:table-cell"
					>
						<DateTime value={race.started_at} />
					</Table.Cell>
					<Table.Cell
						class={[
							'hidden whitespace-nowrap text-right font-mono font-semibold tabular-nums sm:table-cell',
							safetyDeltaClass(race.safety_delta),
						]}
					>
						{safetyDelta(race.safety_delta)}
					</Table.Cell>
					<Table.Cell class="whitespace-nowrap text-right tabular-nums">
						<span
							class={[
								'font-semibold',
								race.finish_position === 1 && 'text-time-best',
								!race.finish_position && 'text-muted-foreground',
							]}
						>
							{finish(race.finish_position)}
						</span>
						<span class="text-muted-foreground">of {race.drivers}</span>
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
