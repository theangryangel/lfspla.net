<script lang="ts">
	import { navigating } from '$app/state';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import DragTimeslipTable from '#lib/components/app/DragTimeslipTable.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import { clubRangeLabel, dragTime, type DragScope } from '#lib/drag.js';
	import {
		driveFilterDefinition,
		hotlapControlFilterDefinitions,
		vehicleClassFilterDefinition,
	} from '#lib/hotlap-filters.js';
	import { setQuery } from '#lib/query.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const base = $derived(`/drag/${encodeURIComponent(data.era.id)}`);
	const loading = $derived(navigating.to !== null);
	const rankOffset = $derived(
		(data.board.pagination.page - 1) * data.board.pagination.per_page,
	);
	const showRank = $derived(data.column === 'lap_time' && data.order === 'asc');

	const scopeTabs = $derived<{ value: DragScope; label: string }[]>(
		data.filters.vehicle
			? [
					{ value: 'drivers', label: 'Personal bests' },
					{ value: 'passes', label: 'All passes' },
				]
			: [
					{ value: 'drivers', label: 'Best per driver' },
					{ value: 'cars', label: 'Best per car' },
					{ value: 'passes', label: 'All passes' },
				],
	);

	const effectiveScope = $derived<DragScope>(
		data.filters.vehicle && data.scope === 'cars' ? 'drivers' : data.scope,
	);

	const paginationLabel = $derived(
		data.scope === 'passes'
			? 'passes'
			: data.scope === 'drivers' && !data.filters.vehicle
				? 'drivers'
				: 'records',
	);

	const filterDefinitions: FilterDefinition[] = $derived([
		...(data.activeTrack.clubs.length
			? [
					{
						key: 'club',
						label: 'ET Club',
						options: data.activeTrack.clubs.map((club) => ({
							value: club.id,
							label: `${club.label} (${clubRangeLabel(club)})`,
						})),
					},
				]
			: []),
		vehicleClassFilterDefinition,
		driveFilterDefinition,
		{
			key: 'vehicle',
			label: 'Car',
			options: data.dragVehicles.map((v) => ({
				value: v.code,
				label: `${v.name} (${v.code})`,
			})),
		},
		{ key: 'lfs_username', label: 'Driver', placeholder: 'LFS username' },
		{ key: 'submitted', label: 'Submission date', dateRange: true },
		...hotlapControlFilterDefinitions(data.countries),
	]);

	function selectScope(next: DragScope) {
		setQuery({
			scope: next === 'drivers' ? '' : next,
			column: '',
			order: '',
			page: '',
		});
	}

	function toggleClub(clubId: string) {
		setQuery({
			club: data.filters.club === clubId ? '' : clubId,
			page: '',
		});
	}

	function selectDrive(drive: string) {
		setQuery({
			drive: drive && data.filters.drive === drive ? '' : drive,
			page: '',
		});
	}
</script>

<div class="mx-auto w-full max-w-screen-2xl min-w-0 space-y-6 p-4 md:p-6">
	<h1 class="sr-only">{data.era.title} Drag Strip Leaderboard</h1>
	<DataSplit
		class="xl:grid-cols-[minmax(0,5fr)_minmax(0,2fr)]"
		secondaryLabelledBy="class-records-title"
	>
		<section class="min-w-0 space-y-4" aria-labelledby="strip-board-title">
			<div class="flex flex-wrap items-center justify-between gap-3">
				<div>
					<h2 id="strip-board-title" class="racing-section-title">
						{data.activeClub ? data.activeClub.label : 'Strip leaderboard'}
					</h2>
					<p class="text-sm text-muted-foreground">
						{#if data.activeClub}
							{clubRangeLabel(data.activeClub)} passes on {data.activeTrack
								.name} ({data.activeTrack.code}).
						{:else if data.scope === 'passes'}
							All validated passes on {data.activeTrack.name} ({data.activeTrack
								.code}).
						{:else}
							Quickest validated passes on {data.activeTrack.name} ({data
								.activeTrack.code}).
						{/if}
					</p>
				</div>

				<div
					role="group"
					aria-label="Leaderboard scope"
					class="inline-flex items-center rounded-lg border border-input bg-background/60"
				>
					{#each scopeTabs as tab, index (tab.value)}
						<button
							type="button"
							aria-pressed={effectiveScope === tab.value}
							onclick={() => selectScope(tab.value)}
							class={[
								'inline-flex h-8 cursor-pointer items-center px-3 text-sm font-medium transition-colors focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-ring',
								index > 0 && 'border-l border-input',
								index === 0 && 'rounded-l-lg',
								index === scopeTabs.length - 1 && 'rounded-r-lg',
								effectiveScope === tab.value
									? 'bg-accent text-accent-foreground'
									: 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
							]}
						>
							{tab.label}
						</button>
					{/each}
				</div>
			</div>

			<FilterBar
				filters={data.filters}
				definitions={filterDefinitions}
				{loading}
				label="Drag filters"
				onApply={(values) => setQuery({ ...values, page: '' })}
			/>

			{#if data.board.items.length}
				<DragTimeslipTable
					entries={data.board.items}
					eraId={data.era.id}
					splits={data.activeTrack.splits}
					vehiclesByCode={data.vehiclesByCode}
					{rankOffset}
					{showRank}
					activeColumn={data.column}
					order={data.order}
					leaderTimeMs={showRank ? (data.leader?.lap_time_ms ?? null) : null}
					caption={`${data.activeTrack.name} drag strip leaderboard`}
				/>
				<PaginationControls
					pagination={data.board.pagination}
					label={paginationLabel}
				/>
			{:else}
				<Empty title="No matching drag passes">
					<p>
						No validated passes on {data.activeTrack.code} match these filters yet.
					</p>
				</Empty>
			{/if}
		</section>

		{#snippet secondary()}
			<div class="min-w-0 space-y-6">
				<section
					class="min-w-0 space-y-3"
					aria-labelledby="class-records-title"
				>
					<div>
						<h2 id="class-records-title" class="racing-section-title">
							Class records
						</h2>
						<p class="text-sm text-muted-foreground">
							Quickest validated ET by drivetrain on {data.activeTrack.code}.
						</p>
					</div>
					<TableFrame appearance="data">
						<Table.Root>
							<Table.Header>
								<Table.Row>
									<Table.Head>Class</Table.Head>
									<Table.Head>Driver / Car</Table.Head>
									<Table.Head class="text-right">ET</Table.Head>
								</Table.Row>
							</Table.Header>
							<Table.Body>
								{#each data.classRecords as record (record.label)}
									{@const vehicle = record.lap
										? data.vehiclesByCode[record.lap.vehicle]
										: undefined}
									{@const active = data.filters.drive === record.drive}
									<Table.Row data-state={active ? 'selected' : undefined}>
										<Table.Cell class="font-medium">
											<button
												type="button"
												aria-pressed={active}
												onclick={() => selectDrive(record.drive)}
												class="cursor-pointer text-left hover:underline dark:hover:text-primary"
											>
												{record.label}
											</button>
										</Table.Cell>
										<Table.Cell class="whitespace-normal">
											{#if record.lap}
												<div class="flex flex-col gap-0.5">
													<span class="flex items-center gap-1">
														<Flag
															code={record.lap.player.flag_code}
															fallback={record.lap.player.country_code}
														/>
														<a
															href={`/drivers/${encodeURIComponent(record.lap.player.lfs_username)}`}
															class="font-medium hover:underline"
														>
															{record.lap.player.display_name}
														</a>
													</span>
													<a
														href={`${base}/${encodeURIComponent(record.lap.track)}/${encodeURIComponent(record.lap.vehicle)}`}
														class="text-xs text-muted-foreground hover:underline"
													>
														{vehicle?.name ?? record.lap.vehicle}
													</a>
												</div>
											{:else}
												<span class="text-muted-foreground">-</span>
											{/if}
										</Table.Cell>
										<Table.Cell
											class="text-right font-mono font-semibold tabular-nums {record.lap
												? 'text-time-best'
												: 'text-muted-foreground'}"
										>
											{record.lap ? dragTime(record.lap.lap_time_ms) : '-'}
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					</TableFrame>
				</section>

				{#if data.clubSummary.length}
					<section class="min-w-0 space-y-3" aria-labelledby="et-clubs-title">
						<div class="flex items-baseline justify-between gap-2">
							<div>
								<h2 id="et-clubs-title" class="racing-section-title">
									ET Clubs
								</h2>
								<p class="text-sm text-muted-foreground">
									Filter drivers by their quickest ET bracket.
								</p>
							</div>
							{#if data.activeClub}
								<button
									type="button"
									onclick={() => setQuery({ club: '', page: '' })}
									class="cursor-pointer text-sm font-medium text-primary hover:underline"
								>
									Clear
								</button>
							{/if}
						</div>

						{#if data.myBest}
							<aside
								aria-label="Your ET club standing"
								class="space-y-1 border-l-2 border-primary bg-muted/30 px-3 py-2 text-sm"
							>
								<div class="flex flex-wrap items-center justify-between gap-2">
									<span class="font-mono font-semibold tabular-nums">
										{dragTime(data.myBest.lap_time_ms)}
									</span>
									{#if data.myClub}
										<Badge variant="secondary">{data.myClub.label}</Badge>
									{/if}
								</div>
								{#if data.myNextTarget}
									<p
										class="font-mono text-xs text-muted-foreground tabular-nums"
									>
										{dragTime(data.myNextTarget.gapMs)} from {data.myNextTarget
											.club.label}
									</p>
								{/if}
							</aside>
						{/if}

						<TableFrame appearance="data">
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>Club</Table.Head>
										<Table.Head class="text-right">Drivers</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each data.clubSummary as entry (entry.club.id)}
										{@const active = data.filters.club === entry.club.id}
										<Table.Row data-state={active ? 'selected' : undefined}>
											<Table.Cell class="font-medium">
												<button
													type="button"
													aria-pressed={active}
													title={clubRangeLabel(entry.club)}
													onclick={() => toggleClub(entry.club.id)}
													class="w-full cursor-pointer text-left hover:underline dark:hover:text-primary"
												>
													{entry.club.label}
												</button>
											</Table.Cell>
											<Table.Cell class="text-right font-semibold tabular-nums">
												{entry.members.toLocaleString()}
											</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</TableFrame>
					</section>
				{/if}
			</div>
		{/snippet}
	</DataSplit>
</div>
