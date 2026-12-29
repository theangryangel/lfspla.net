<script lang="ts">
	import type { Snippet } from 'svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import { page } from '$app/state';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import {
		type Hotlap,
		type EraSummary,
		type HotlapListColumn,
		type Ordering,
		type PaginatedResponseHotlap,
		useApi,
	} from '#lib/api.js';
	import { lapTime } from '#lib/format.js';

	import type { ListHotlapsRequest } from '@lfsplanet/sdk/api';
	import CompareButton from '#lib/components/app/CompareButton.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import PlayerBadge from '#lib/components/app/PlayerBadge.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import HotlapDownloads from '#lib/components/app/HotlapDownloads.svelte';
	import SortableHead from '#lib/components/app/SortableHead.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';

	import * as Table from '#lib/components/ui/table/index.js';
	import * as Tabs from '#lib/components/ui/tabs/index.js';

	import { useSession } from '#lib/session.svelte.js';
	import { setQuery } from '#lib/query.js';

	const api = useApi();

	type View = 'all' | 'world_records' | 'longest_standing' | 'mine' | 'by_era';

	let {
		eraId,
		lfsUsername,
		refreshKey,
		eras = [],
		views = ['all', 'world_records', 'longest_standing', 'mine'],
		defaultView = 'all',
		perPage = 25,
		appearance = 'default',
		title = 'Hotlaps',
		hideTitle = false,
		nested = false,
		showContributions = true,
		showDownloads = false,
		eraBreakdown,
		lapFilters = {},
		filterMode = false,
	}: {
		eraId?: string;
		lfsUsername?: string;
		refreshKey?: unknown;
		eras?: Pick<EraSummary, 'id' | 'title'>[];
		views?: View[];
		defaultView?: View;
		perPage?: number;
		appearance?: 'default' | 'data';
		title?: string;
		/** Keep the heading for screen readers only: the tabs name the views. */
		hideTitle?: boolean;
		/** Inside another set of tabs: these are a level below, even untitled. */
		nested?: boolean;
		showContributions?: boolean;
		showDownloads?: boolean;
		eraBreakdown?: Snippet;
		filterMode?: boolean;
		lapFilters?: Pick<
			ListHotlapsRequest,
			| 'track'
			| 'vehicle'
			| 'class'
			| 'drive'
			| 'country'
			| 'controller'
			| 'wind'
			| 'manual_clutch'
			| 'manual_shifter'
			| 'automatic_gears'
			| 'brake_help'
			| 'abs_enabled'
			| 'lfs_username'
		>;
	} = $props();

	const session = useSession();
	let response = $state<PaginatedResponseHotlap | null>(null);
	let loading = $state(true);
	let unavailable = $state(false);

	const requestedView = $derived(
		((page.url.searchParams.get('view') ?? '') ||
			((page.url.searchParams.get('mine') ?? '') === 'true'
				? 'mine'
				: defaultView)) as View,
	);
	const view = $derived(
		views.includes(requestedView) &&
			(requestedView !== 'mine' || session.signedIn) &&
			(requestedView !== 'by_era' || !!eraBreakdown)
			? requestedView
			: defaultView,
	);
	const column = $derived(
		((page.url.searchParams.get('column') ?? '') ||
			'submitted') as HotlapListColumn,
	);
	const order = $derived(
		((page.url.searchParams.get('order') ?? '') ||
			((
				filterMode
					? page.url.searchParams.get('world_records') === 'true'
					: view === 'longest_standing'
			)
				? 'asc'
				: 'desc')) as Ordering,
	);
	const worldRecords = $derived(
		filterMode
			? page.url.searchParams.get('world_records') === 'true'
			: view === 'world_records' || view === 'longest_standing',
	);
	const mine = $derived(
		session.signedIn &&
			(filterMode
				? page.url.searchParams.get('mine') === 'true'
				: view === 'mine'),
	);
	const filters: ListHotlapsRequest = $derived({
		...lapFilters,
		era_id: eraId,
		lfs_username: lfsUsername ?? lapFilters.lfs_username,
		state: mine ? undefined : 'valid',
		mine: mine ? true : undefined,
		rank: worldRecords ? 1 : undefined,
		page: Number((page.url.searchParams.get('page') ?? '') || 1),
		per_page: perPage,
		column,
		order,
		submitted_from: page.url.searchParams.get('submitted_from') || undefined,
		submitted_before:
			page.url.searchParams.get('submitted_before') || undefined,
	});

	$effect(() => {
		if (
			!filterMode &&
			(requestedView !== view ||
				(page.url.searchParams.get('mine') ?? '') === 'true')
		) {
			void setQuery({ view, mine: '', page: '' }, true);
		}
	});

	$effect(() => {
		void refreshKey;
		if (!filterMode && view === 'by_era') return;
		const params = filters;
		const controller = new AbortController();
		void load(params, controller.signal);
		return () => controller.abort();
	});

	async function load(params: ListHotlapsRequest, signal: AbortSignal) {
		loading = true;
		unavailable = false;
		try {
			const result = await api.hotlaps.listHotlaps(params, {
				abortSignal: signal,
			});
			if (!signal.aborted) response = result;
		} catch {
			if (!signal.aborted) {
				response = null;
				unavailable = true;
			}
		} finally {
			if (!signal.aborted) loading = false;
		}
	}

	function changeView(value: string) {
		if (views.includes(value as View)) {
			void setQuery({
				view: value,
				mine: '',
				page: '',
				...(value === 'longest_standing' || view === 'longest_standing'
					? { column: '', order: '' }
					: {}),
			});
		}
	}

	// Tabs that name views are a display level. Standing in for a hidden
	// heading, they take its level; under a visible one, the tab level.
	const tabClass = $derived(
		appearance === 'data'
			? `${hideTitle && !nested ? 'racing-section-title' : 'racing-tab'} px-2 data-active:after:bg-brand-yellow`
			: undefined,
	);
	const items = $derived(response?.items ?? []);
	const pagination = $derived(response?.pagination);
</script>

{#snippet results()}
	{#if !filterMode && view === 'by_era' && eraBreakdown}
		{@render eraBreakdown()}
	{:else if loading && !response}
		<p class="py-10 text-center text-sm text-muted-foreground" role="status">
			Loading hotlaps...
		</p>
	{:else if unavailable}
		<Empty title="Hotlaps unavailable">
			<p>The hotlap feed could not be loaded.</p>
		</Empty>
	{:else if items.length === 0}
		<div
			aria-busy={loading}
			class={['transition-opacity', loading && 'opacity-60']}
		>
			{#if loading}<p class="sr-only" role="status">Loading hotlaps...</p>{/if}
			<Empty
				title={pagination && pagination.total_items > 0
					? 'No hotlaps on this page'
					: mine
						? 'No uploads yet'
						: worldRecords
							? 'No world records yet'
							: 'No hotlaps yet'}
			>
				{#if pagination && pagination.total_items > 0}
					<p>Choose another page below.</p>
				{/if}
			</Empty>
			{#if pagination && pagination.total_items > 0}
				<div class="p-4">
					<PaginationControls {pagination} label="hotlaps" />
				</div>
			{/if}
		</div>
	{:else}
		<div
			aria-busy={loading}
			class={['transition-opacity', loading && 'opacity-60']}
		>
			{#if loading}<p class="sr-only" role="status">Loading hotlaps...</p>{/if}
			<TableFrame {appearance}>
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<SortableHead
							column="submitted"
							label="Submitted"
							activeColumn={column}
							{order}
						/>
						{#if !lfsUsername}
							<SortableHead
								column="driver"
								label="Driver"
								activeColumn={column}
								{order}
							/>
						{/if}
						{#if !eraId}<Table.Head>Era</Table.Head>{/if}
						<Table.Head>Track / Vehicle</Table.Head>
						<SortableHead
							column="rank"
							label="Rank"
							shortLabel="#"
							activeColumn={column}
							{order}
						/>
						<SortableHead
							column="lap_time"
							label="Lap time"
							activeColumn={column}
							{order}
						/>
						{#if showContributions}<Table.Head>Contributes to</Table.Head>{/if}
						{#if mine}<Table.Head>State</Table.Head>{/if}
						{#if showDownloads}<Table.Head>Replay</Table.Head>{/if}
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each items as lap (lap.id)}
						{@const isRecord = lap.position === 1}
						<Table.Row>
							<Table.Cell class="text-muted-foreground">
								<DateTime value={lap.created_at} />
							</Table.Cell>
							{#if !lfsUsername}
								<Table.Cell>
									<div class="flex w-max items-center gap-1">
										<Flag
											code={lap.player.flag_code}
											fallback={lap.player.country_code}
										/>
										<a
											class="shrink-0 whitespace-nowrap font-medium hover:underline"
											href="/drivers/{encodeURIComponent(
												lap.player.lfs_username,
											)}"
										>
											{lap.player.display_name}
										</a>
										{#each lap.player.badges ?? [] as badge (badge.id)}
											<PlayerBadge {badge} />
										{/each}
										<CompareButton driver={lap.player} />
									</div>
								</Table.Cell>
							{/if}
							{#if !eraId}
								<Table.Cell>
									<a class="hover:underline" href={`/hotlaps/${lap.era_id}`}>
										<Badge variant="secondary">
											{eras.find((era) => era.id === lap.era_id)?.title ??
												lap.era_id}
										</Badge>
									</a>
								</Table.Cell>
							{/if}
							<Table.Cell>
								{#if lap.vehicle}
									<a
										class="hover:underline"
										href={`/hotlaps/${lap.era_id}/charts/${encodeURIComponent(lap.track)}/${encodeURIComponent(lap.vehicle)}`}
									>
										{lap.track} / {lap.vehicle}
									</a>
								{:else}{lap.track} / -{/if}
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
							{#if showContributions}
								<Table.Cell>
									<div class="flex flex-wrap gap-1">
										{#each lap.contributes_to as ranking (ranking.id)}
											<Badge
												variant="outline"
												href={`/hotlaps/${lap.era_id}/rankings/${encodeURIComponent(ranking.id)}`}
											>
												{ranking.title}
											</Badge>
										{:else}<span class="text-muted-foreground">-</span>{/each}
									</div>
								</Table.Cell>
							{/if}
							{#if mine}<Table.Cell class="capitalize">
									{lap.state.replace('_', ' ')}
								</Table.Cell>{/if}
							{#if showDownloads}<Table.Cell>
									<HotlapDownloads hotlap={lap} />
								</Table.Cell>{/if}
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</TableFrame>
		{#if pagination}
			<div class="py-4">
				<PaginationControls {pagination} label="hotlaps" />
			</div>
		{/if}
		</div>
	{/if}
{/snippet}

{#if filterMode}
	{@render results()}
{:else}
	<Tabs.Root value={view} onValueChange={changeView} class="min-w-0">
		<div class="flex flex-wrap items-center gap-4">
			<h2
				class={hideTitle
					? 'sr-only'
					: appearance === 'data'
						? 'racing-section-title'
						: 'text-lg font-semibold'}
			>
				{title}
			</h2>
			<Tabs.List
				aria-label={eraBreakdown ? 'Driver record views' : 'Hotlap views'}
				class="max-w-full flex-nowrap justify-start overflow-x-auto group-data-horizontal/tabs:h-auto"
			>
				{#if views.includes('by_era') && eraBreakdown}
					<Tabs.Trigger class={tabClass} value="by_era">
						Record by era
					</Tabs.Trigger>
				{/if}
				{#if views.includes('all')}<Tabs.Trigger class={tabClass} value="all">
						All hotlaps
					</Tabs.Trigger>{/if}
				{#if views.includes('world_records')}
					<Tabs.Trigger class={tabClass} value="world_records">
						World records
					</Tabs.Trigger>
				{/if}
				{#if views.includes('longest_standing')}
					<Tabs.Trigger class={tabClass} value="longest_standing">
						Longest standing WRs
					</Tabs.Trigger>
				{/if}
				{#if views.includes('mine') && session.signedIn}
					<Tabs.Trigger class={tabClass} value="mine">Mine</Tabs.Trigger>
				{/if}
			</Tabs.List>
		</div>
		<Tabs.Content value={view}>{@render results()}</Tabs.Content>
	</Tabs.Root>
{/if}
