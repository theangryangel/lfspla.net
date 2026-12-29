<script lang="ts">
	import type {
		Hotlap,
		HotlapListColumn,
		Ordering,
		VehicleSummary,
	} from '#lib/api.js';
	import { backHalfMs, dragDelta, dragTime } from '#lib/drag.js';
	import { controlTags, steeringLabels } from '#lib/format.js';
	import { driveShortLabels } from '#lib/hotlap-filters.js';
	import { useSession } from '#lib/session.svelte.js';
	import { mergeProps } from 'bits-ui';
	import GitCompare from '@lucide/svelte/icons/git-compare';
	import * as Tooltip from '#lib/components/ui/tooltip/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import SortableHead from '#lib/components/app/SortableHead.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import PlayerBadge from '#lib/components/app/PlayerBadge.svelte';
	import CompareButton from '#lib/components/app/CompareButton.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import HotlapDownloads from '#lib/components/app/HotlapDownloads.svelte';
	import FloatingPanel from '#lib/components/app/FloatingPanel.svelte';
	import HotlapComparison from '#lib/components/app/HotlapComparison.svelte';

	let {
		entries,
		eraId,
		splits = [],
		vehiclesByCode = {},
		rankOffset = 0,
		showRank = true,
		useEntryPosition = false,
		rankSortable = false,
		activeColumn,
		order = 'asc',
		showVehicle = true,
		leaderTimeMs = null,
		caption = 'Drag strip timeslips',
	}: {
		entries: Hotlap[];
		eraId: string;
		splits?: string[];
		vehiclesByCode?: Record<string, VehicleSummary>;
		rankOffset?: number;
		showRank?: boolean;
		/** Use each row's canonical chart `entry.position` instead of page offset. */
		useEntryPosition?: boolean;
		/** Make the `#` column sortable via `column=rank`. */
		rankSortable?: boolean;
		/** Active sort column when table headers are sortable. */
		activeColumn?: HotlapListColumn;
		order?: Ordering;
		showVehicle?: boolean;
		/** Optional leader ET to display `+gap` column against. */
		leaderTimeMs?: number | null;
		caption?: string;
	} = $props();

	const session = useSession();
	const split1Label = $derived(splits[0] || 'Split 1');

	let selectedPasses = $state<Hotlap[]>([]);
	function togglePass(lap: Hotlap) {
		selectedPasses = selectedPasses.some((entry) => entry.id === lap.id)
			? selectedPasses.filter((entry) => entry.id !== lap.id)
			: selectedPasses.length < 2
				? [...selectedPasses, lap]
				: selectedPasses;
	}
</script>

{#if selectedPasses.length}
	<FloatingPanel placement="top-right">
		<HotlapComparison
			laps={selectedPasses}
			drag
			{splits}
			onRemove={togglePass}
			onClear={() => (selectedPasses = [])}
		/>
	</FloatingPanel>
{/if}

<TableFrame appearance="data">
	<Table.Root>
		<Table.Caption class="sr-only">{caption}</Table.Caption>
		<Table.Header>
			<Table.Row>
				{#if showRank}
					{#if activeColumn && rankSortable}
						<SortableHead
							column="rank"
							{activeColumn}
							{order}
							label="Rank"
							shortLabel="#"
							centered
							class="w-12"
						/>
					{:else}
						<Table.Head class="w-12 text-center">#</Table.Head>
					{/if}
				{/if}
				{#if activeColumn}
					<SortableHead
						column="driver"
						{activeColumn}
						{order}
						label="Driver"
					/>
				{:else}
					<Table.Head>Driver</Table.Head>
				{/if}
				{#if showVehicle}<Table.Head>Car</Table.Head>{/if}
				<Table.Head
					class="w-24 whitespace-nowrap"
					title={`Elapsed time at ${split1Label}`}
				>
					{split1Label}
				</Table.Head>
				<Table.Head
					class="w-24 whitespace-nowrap"
					title={`Back-half time from ${split1Label} to finish`}
				>
					Back half
				</Table.Head>
				{#if activeColumn}
					<SortableHead
						column="lap_time"
						{activeColumn}
						{order}
						label="ET"
						class="w-28 whitespace-nowrap"
						title="Elapsed time"
					/>
				{:else}
					<Table.Head class="w-28 whitespace-nowrap" title="Elapsed time">
						ET
					</Table.Head>
				{/if}
				{#if leaderTimeMs !== null}
					<Table.Head class="w-24 whitespace-nowrap">Gap</Table.Head>
				{/if}
				<Table.Head>Controls</Table.Head>
				{#if activeColumn}
					<SortableHead
						column="submitted"
						{activeColumn}
						{order}
						label="Set"
					/>
				{:else}
					<Table.Head>Set</Table.Head>
				{/if}
				<Table.Head>Replay</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each entries as entry, index (entry.id)}
				{@const rank = useEntryPosition
					? entry.position
					: rankOffset + index + 1}
				{@const isLeader = showRank && rank === 1}
				{@const selected = selectedPasses.some((lap) => lap.id === entry.id)}
				{@const vehicle = vehiclesByCode[entry.vehicle]}
				{@const backHalf = backHalfMs(entry)}
				{@const driveTag = vehicle?.drive
					? driveShortLabels[vehicle.drive]
					: undefined}
				<Table.Row
					data-state={selected || entry.player.id === session.player?.id
						? 'selected'
						: undefined}
				>
					{#if showRank}
						<Table.Cell
							class="text-center tabular-nums {isLeader
								? 'font-semibold text-time-best'
								: ''}"
						>
							{rank ?? '-'}
						</Table.Cell>
					{/if}
					<Table.Cell>
						<div class="flex w-max items-center gap-1">
							<Flag
								code={entry.player.flag_code}
								fallback={entry.player.country_code}
							/>
							<a
								class="shrink-0 whitespace-nowrap font-medium hover:underline dark:hover:text-primary"
								href={`/drivers/${encodeURIComponent(entry.player.lfs_username)}`}
							>
								{entry.player.display_name}
							</a>
							{#each entry.player.badges ?? [] as playerBadge, i (i)}
								<PlayerBadge badge={playerBadge} />
							{/each}
							<CompareButton driver={entry.player} />
						</div>
					</Table.Cell>
					{#if showVehicle}
						<Table.Cell>
							<div class="flex flex-wrap items-center gap-1.5">
								<a
									class="font-medium hover:underline dark:hover:text-primary"
									href={`/drag/${encodeURIComponent(eraId)}/${encodeURIComponent(entry.track)}/${encodeURIComponent(entry.vehicle)}`}
								>
									{vehicle?.name ?? entry.vehicle}
								</a>
								{#if driveTag}
									<Badge
										variant="outline"
										class="font-normal text-muted-foreground"
									>
										{driveTag}
									</Badge>
								{/if}
							</div>
						</Table.Cell>
					{/if}
					<Table.Cell
						class="whitespace-nowrap font-mono tabular-nums text-muted-foreground"
					>
						{entry.split_1_ms > 0 ? dragTime(entry.split_1_ms) : '-'}
					</Table.Cell>
					<Table.Cell
						class="whitespace-nowrap font-mono tabular-nums text-muted-foreground"
					>
						{dragTime(backHalf)}
					</Table.Cell>
					<Table.Cell
						class="whitespace-nowrap font-mono font-semibold tabular-nums {isLeader
							? 'text-time-best'
							: ''}"
					>
						<div class="flex items-center justify-between gap-2">
							<span>{dragTime(entry.lap_time_ms)}</span>
							<Tooltip.Root>
								<Tooltip.Trigger>
									{#snippet child({ props })}
										<Button
											{...mergeProps(props, {
												onclick: () => togglePass(entry),
											})}
											variant={selected ? 'outline' : 'ghost'}
											size="icon-sm"
											class="size-7 shrink-0"
											aria-pressed={selected}
											disabled={!selected && selectedPasses.length === 2}
											aria-label={`${selected ? 'Remove' : 'Compare'} ${entry.player.display_name}'s pass, ${dragTime(entry.lap_time_ms)}`}
										>
											<GitCompare class="size-4" aria-hidden="true" />
										</Button>
									{/snippet}
								</Tooltip.Trigger>
								<Tooltip.Content>
									{selected ? 'Remove pass from comparison' : 'Compare pass'}
								</Tooltip.Content>
							</Tooltip.Root>
						</div>
					</Table.Cell>
					{#if leaderTimeMs !== null}
						<Table.Cell
							class="whitespace-nowrap font-mono tabular-nums text-muted-foreground"
						>
							{entry.lap_time_ms <= leaderTimeMs
								? '-'
								: dragDelta(entry.lap_time_ms - leaderTimeMs)}
						</Table.Cell>
					{/if}
					<Table.Cell class="max-w-64 whitespace-normal">
						<div class="flex max-w-60 flex-wrap items-center gap-1.5">
							<Badge
								variant="outline"
								class="font-normal text-muted-foreground"
							>
								{steeringLabels[entry.steering]}
							</Badge>
							{#each controlTags(entry) as tag (tag)}
								<Badge
									variant="outline"
									class="font-normal text-muted-foreground"
								>
									{tag}
								</Badge>
							{/each}
						</div>
					</Table.Cell>
					<Table.Cell class="whitespace-nowrap text-muted-foreground">
						<DateTime value={entry.created_at} /> - {entry.game_version}
					</Table.Cell>
					<Table.Cell>
						<HotlapDownloads hotlap={entry} />
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
