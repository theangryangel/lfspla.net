<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import DriverCell from './DriverCell.svelte';
	import type { ZincRaceSummary } from '#lib/api.js';
	import { raceLength } from '#lib/zinc.js';

	let { races }: { races: ZincRaceSummary[] } = $props();
</script>

<TableFrame appearance="data">
	<Table.Root aria-label="Races">
		<Table.Header>
			<Table.Row>
				<Table.Head class="w-1/2">Race</Table.Head>
				<Table.Head class="hidden md:table-cell">Length</Table.Head>
				<Table.Head class="w-1/2">Winner</Table.Head>
				<Table.Head class="hidden text-right sm:table-cell">Drivers</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each races as race (race.id)}
				<Table.Row>
					<Table.Cell class="max-w-0 py-3 whitespace-normal">
						<a
							href="/zinc/races/{race.id}"
							class="group flex min-w-0 items-center gap-3"
						>
							<div
								class="hidden w-16 shrink-0 overflow-hidden rounded-xs border border-border sm:block"
							>
								<Thumbnail
									src={race.circuit.track.image?.url ??
										race.circuit.track.outline?.url}
								/>
							</div>
							<div class="min-w-0">
								<div class="flex flex-wrap items-baseline gap-x-2">
									<span
										class="truncate font-semibold text-foreground group-hover:underline"
									>
										{race.circuit.name}
									</span>
									<span class="font-mono text-xs text-muted-foreground">
										#{race.id}
									</span>
									<span class="font-mono text-xs text-muted-foreground">
										{race.circuit.track.code}
									</span>
								</div>
								<p class="truncate text-xs text-muted-foreground">
									<DateTime value={race.started_at} />
									{#if race.circuit.layout}
										- <span class="font-mono text-foreground/80">
											{race.circuit.layout}
										</span>
									{/if}
								</p>
							</div>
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
