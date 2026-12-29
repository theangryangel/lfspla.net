<script lang="ts">
	import { navigating, page } from '$app/state';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import DragTimeslipTable from '#lib/components/app/DragTimeslipTable.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import type { HotlapListColumn, Ordering } from '#lib/api.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import { backHalfMs, dragTime, splitLabel } from '#lib/drag.js';
	import {
		driveShortLabels,
		hotlapControlFilterDefinitions,
	} from '#lib/hotlap-filters.js';
	import { setQuery } from '#lib/query.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const base = $derived(`/drag/${encodeURIComponent(data.era.id)}`);
	const backHref = $derived(
		data.dragTracks.length > 1 && data.track
			? `${base}?track=${encodeURIComponent(data.track.code)}`
			: base,
	);
	const loading = $derived(navigating.to !== null);
	const entries = $derived(data.chart?.items ?? []);
	const record = $derived(data.chart?.world_record ?? null);
	const driveTag = $derived(
		data.vehicle?.drive ? driveShortLabels[data.vehicle.drive] : undefined,
	);
	const requestedColumn = $derived(page.url.searchParams.get('column') ?? '');
	const column = $derived(
		(requestedColumn === 'set'
			? 'submitted'
			: requestedColumn || 'rank') as HotlapListColumn,
	);
	const order = $derived(
		((page.url.searchParams.get('order') ?? '') || 'asc') as Ordering,
	);

	const filterDefinitions: FilterDefinition[] = $derived(
		hotlapControlFilterDefinitions(data.countries),
	);
</script>

{#if data.track && data.vehicle}
	<PageIdentity label="Drag car identity">
		<div class="space-y-3 py-1">
			<BackLink href={backHref} label="strip leaderboard" />
			<div class="flex flex-wrap items-center gap-4">
				{#if data.vehicle.image?.url}
					<Thumbnail
						src={data.vehicle.image.url}
						class="w-24 shrink-0 rounded-sm bg-transparent ring-1 ring-border"
					/>
				{/if}
				<div class="min-w-0 space-y-1">
					<h1 class="racing-page-title break-words">
						{data.vehicle.name}
					</h1>
					<div
						class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground"
					>
						<span>{data.track.name} ({data.track.code})</span>
						<span>·</span>
						<span>{data.vehicle.code}</span>
						{#if driveTag}
							<Badge variant="outline" class="font-normal">
								{driveTag}
							</Badge>
						{/if}
					</div>
				</div>
			</div>
		</div>
		{#snippet highlight()}
			{#if record}
				<RecordHighlight title="Car record" variant="purple">
					<p
						class="relative text-right font-mono text-2xl font-bold whitespace-nowrap tabular-nums lg:text-3xl"
					>
						{dragTime(record.lap_time_ms)}
					</p>
					<p
						class="relative text-right font-mono text-xs whitespace-nowrap opacity-85 tabular-nums"
					>
						{splitLabel(data.track)}
						{record.split_1_ms > 0 ? dragTime(record.split_1_ms) : '-'} · Back
						half {dragTime(backHalfMs(record))}
					</p>
					<div
						class="relative flex flex-wrap items-center justify-end gap-2 text-sm"
					>
						<a
							class="flex min-w-0 items-center gap-2 font-medium hover:underline"
							href={`/drivers/${encodeURIComponent(record.player.lfs_username)}`}
						>
							<Flag
								code={record.player.flag_code}
								fallback={record.player.country_code}
							/>
							<span class="break-words">{record.player.display_name}</span>
						</a>
					</div>
				</RecordHighlight>
			{/if}
		{/snippet}
	</PageIdentity>

	<div class="mx-auto w-full max-w-screen-2xl min-w-0 space-y-6 p-4 md:p-6">
		<FilterBar
			filters={data.filters}
			definitions={filterDefinitions}
			{loading}
			label="Car pass filters"
			onApply={(values) => setQuery({ ...values, page: '' })}
		/>

		{#if entries.length}
			<DragTimeslipTable
				{entries}
				eraId={data.era.id}
				splits={data.track.splits}
				vehiclesByCode={data.vehiclesByCode}
				useEntryPosition
				rankSortable
				activeColumn={column}
				{order}
				showVehicle={false}
				leaderTimeMs={record?.lap_time_ms ?? null}
				caption={`${data.vehicle.name} timeslips on ${data.track.name}`}
			/>
			{#if data.chart}
				<PaginationControls
					pagination={data.chart.pagination}
					label="drivers"
				/>
			{/if}
		{:else}
			<Empty title="No passes for this car yet">
				<p>
					No validated passes for {data.vehicle.name} on {data.track.code} match these
					filters.
				</p>
			</Empty>
		{/if}
	</div>
{:else}
	<div class="mx-auto w-full max-w-screen-2xl min-w-0 p-4 md:p-6">
		<Empty title="No drag chart for that combination">
			<p>
				{data.era.title} does not pair {page.params.vehicle} with {page.params
					.track}.
			</p>
		</Empty>
	</div>
{/if}
