<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import type { Hotlap } from '#lib/api.js';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import Flag from '#lib/components/app/Flag.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import { lapTime } from '#lib/format.js';
	let {
		laps,
		showEra = false,
		compact = false,
	}: { laps: Hotlap[] | null; showEra?: boolean; compact?: boolean } = $props();
</script>

{#if laps === null}
	<Empty title="Recent laps unavailable" />
{:else if laps.length && compact}
	<ul class="racing-data divide-y border-y text-sm" aria-label="Recent hotlaps">
		{#each laps as lap (lap.id)}
			<li class="space-y-2 py-3">
				<div class="flex min-w-0 items-start justify-between gap-3">
					<a
						href={`/drivers/${encodeURIComponent(lap.player.lfs_username)}`}
						class="flex min-w-0 items-center gap-2 font-semibold hover:underline"
					>
						<Flag
							code={lap.player.flag_code}
							fallback={lap.player.country_code}
							class="shrink-0"
						/>
						<span class="truncate">{lap.player.display_name}</span>
					</a>
					<span
						class={[
							'shrink-0 font-mono tabular-nums',
							lap.position === 1 && 'font-semibold text-time-best',
						]}
					>
						{lapTime(lap.lap_time_ms)}
					</span>
				</div>
				<div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
					{#if lap.vehicle}<a
							class="font-medium hover:underline"
							href={`/hotlaps/${encodeURIComponent(lap.era_id)}/charts/${encodeURIComponent(lap.track)}/${encodeURIComponent(lap.vehicle)}`}
						>
							{lap.track} / {lap.vehicle}
						</a>{:else}<span>{lap.track}</span>{/if}
					{#if lap.position}<span
							class={[
								'text-xs text-muted-foreground',
								lap.position === 1 && 'text-time-best',
							]}
						>
							{lap.position === 1 ? 'World record' : `#${lap.position}`}
						</span>{/if}
				</div>
				<div
					class="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-xs text-muted-foreground"
				>
					{#if showEra}<a
							href={`/hotlaps/${encodeURIComponent(lap.era_id)}`}
							class="hover:underline"
						>
							{lap.era_title}
						</a>{/if}
					<DateTime value={lap.created_at} />
				</div>
			</li>
		{/each}
	</ul>
{:else if laps.length}
	<TableFrame appearance="data">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>Submitted</Table.Head>
					<Table.Head>Driver</Table.Head>
					{#if showEra}<Table.Head>Era</Table.Head>{/if}
					<Table.Head>Track / Vehicle</Table.Head>
					<Table.Head>#</Table.Head>
					<Table.Head>Lap time</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each laps as lap (lap.id)}
					{@const isRecord = lap.position === 1}
					<Table.Row>
						<Table.Cell class="text-muted-foreground">
							<DateTime value={lap.created_at} />
						</Table.Cell>
						<Table.Cell>
							<div class="flex w-max items-center gap-1">
								<Flag
									code={lap.player.flag_code}
									fallback={lap.player.country_code}
								/>
								<a
									class="font-medium hover:underline"
									href={`/drivers/${encodeURIComponent(lap.player.lfs_username)}`}
								>
									{lap.player.display_name}
								</a>
							</div>
						</Table.Cell>
						{#if showEra}<Table.Cell>
								<Badge
									variant="outline"
									href={`/hotlaps/${encodeURIComponent(lap.era_id)}`}
								>
									{lap.era_title}
								</Badge>
							</Table.Cell>{/if}
						<Table.Cell>
							{#if lap.vehicle}<a
									class="hover:underline"
									href={`/hotlaps/${encodeURIComponent(lap.era_id)}/charts/${encodeURIComponent(lap.track)}/${encodeURIComponent(lap.vehicle)}`}
								>
									{lap.track} / {lap.vehicle}
								</a>{:else}{lap.track} / —{/if}
						</Table.Cell>
						<Table.Cell
							class="tabular-nums {isRecord
								? 'font-semibold text-time-best'
								: ''}"
						>
							{lap.position ?? '-'}
						</Table.Cell>
						<Table.Cell
							class="font-mono tabular-nums {isRecord
								? 'font-semibold text-time-best'
								: ''}"
						>
							{lapTime(lap.lap_time_ms)}
						</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</TableFrame>
{:else}<Empty title="No laps yet" />{/if}
