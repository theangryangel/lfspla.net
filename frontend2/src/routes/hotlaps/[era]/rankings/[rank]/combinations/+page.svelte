<script lang="ts">
	import DateTime from '#lib/components/app/DateTime.svelte';
	import { page } from '$app/state';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import { Button } from '#lib/components/ui/button/index.js';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Panel from '#lib/components/app/Panel.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import Choices from '#lib/components/app/Choices.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import Progress from '#lib/components/app/Progress.svelte';
	import { delta, lapTime, pageItems } from '#lib/format.js';
	import { setQuery } from '#lib/query.js';
	import { useSession } from '#lib/session.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const rules = $derived(data.ranking?.rules);
	const session = useSession();
	const base = $derived(`/hotlaps/${data.era.id}`);
	const search = $derived(page.url.searchParams.get('q') ?? '');
	const status = $derived(
		session.signedIn
			? (page.url.searchParams.get('status') ?? '') || 'All'
			: 'All',
	);

	const rows = $derived(
		(data.ranking?.charts ?? []).map((chart) => ({
			...chart,
			track: chart.chart.track.code,
			vehicle: chart.chart.vehicle.code,
			key: `${chart.chart.track.code}/${chart.chart.vehicle.code}`,
			lapTimeMs: chart.my_hotlap?.lap_time_ms ?? null,
			position: chart.my_hotlap?.position ?? null,
			distanceToWorldRecordMs:
				chart.my_hotlap?.distance_to_world_record_ms ?? null,
			splits: chart.my_hotlap
				? [
						chart.my_hotlap.split_1_ms,
						chart.my_hotlap.split_2_ms,
						chart.my_hotlap.split_3_ms,
						chart.my_hotlap.split_4_ms,
					]
						.filter((split) => split > 0)
						.slice(0, -1)
				: [],
			createdAt: chart.my_hotlap?.created_at ?? null,
			gameVersion: chart.my_hotlap?.game_version ?? null,
			sprUrl: chart.my_hotlap?.spr?.url ?? null,
		})),
	);
	const completed = $derived(
		rows.filter((row) => row.lapTimeMs !== null).length,
	);

	const filtered = $derived(
		rows.filter(
			(row) =>
				row.key
					.toLowerCase()
					.includes(search.toLowerCase().replace(/\s*\/\s*/g, '/')) &&
				(status === 'All' ||
					(status === 'Missing'
						? row.lapTimeMs === null
						: row.lapTimeMs !== null)),
		),
	);
	const paged = $derived(
		pageItems(filtered, Number((page.url.searchParams.get('page') ?? '') || 1)),
	);
</script>

{#if rules}
	<div class="racing-data space-y-6">
		<p class="text-sm leading-relaxed text-muted-foreground">
			Each chart has a benchmark of <strong class="text-foreground">
				{rules.benchmark_percent}%
			</strong>
			of its world record; a driver's handicap is the total time their fastest lap
			on each chart falls above that benchmark, so the lowest handicap leads. National
			and team standings count up to
			<strong class="text-foreground">{rules.nation_driver_limit}</strong>
			drivers per group on each chart. Points follow global chart position, from
			<strong class="text-foreground">{rules.nation_max_points}</strong> for
			first place down to one point for position {rules.nation_max_points}.
		</p>
		<p class="text-sm leading-relaxed text-muted-foreground">
			Team standings use current membership. A driver's laps can count for each
			team they belong to; disbanded teams are excluded.
		</p>
		<Panel title="Combinations" surface={false} appearance="data" flush>
			<div class="space-y-4">
				<div class="flex flex-wrap items-center gap-3">
					<Input
						class="sm:max-w-xs"
						aria-label="Search combinations"
						placeholder="Search combinations..."
						value={search}
						oninput={(e) =>
							setQuery({ q: e.currentTarget.value, page: '' }, true)}
					/>
					{#if session.signedIn}
						<Choices
							label="Completion"
							value={status}
							options={['All', 'Missing', 'Completed']}
							onValueChange={(v) => setQuery({ status: v, page: '' })}
						/>
						<div class="sm:ml-auto">
							<Progress value={completed} total={rows.length} />
						</div>
					{/if}
				</div>
				{#if filtered.length}
					<TableFrame appearance="data">
						<div class="[&_caption]:px-4 [&_caption]:pb-4">
							<Table.Root aria-label="Ranking combinations">
								<Table.Header>
									<Table.Row>
										<Table.Head>Track / Vehicle</Table.Head>
										<Table.Head class="text-center">#</Table.Head>
										<Table.Head class="w-24 whitespace-nowrap">
											Lap time
										</Table.Head>
										<Table.Head
											class="w-24 whitespace-nowrap"
											title="Difference from the current world record"
										>
											To WR
										</Table.Head>
										<Table.Head class="w-24 whitespace-nowrap" title="Split 1">
											S1
										</Table.Head>
										<Table.Head class="w-24 whitespace-nowrap" title="Split 2">
											S2
										</Table.Head>
										<Table.Head class="w-24 whitespace-nowrap" title="Split 3">
											S3
										</Table.Head>
										<Table.Head>Set</Table.Head>
										<Table.Head>Replay</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each paged.items as row (row.key)}
										<Table.Row>
											<Table.Cell
												class={row.position === 1
													? 'shadow-[inset_3px_0_0_var(--time-best)]'
													: undefined}
											>
												<a
													class="font-mono font-medium hover:underline"
													href="{base}/charts/{row.track}/{row.vehicle}"
												>
													{row.track} / {row.vehicle}
												</a>
											</Table.Cell>
											<Table.Cell
												class="text-center tabular-nums {row.position === 1
													? 'text-time-best'
													: ''}"
											>
												{row.position ?? '-'}
											</Table.Cell>
											<Table.Cell
												class="w-24 whitespace-nowrap font-mono font-semibold tabular-nums {row.position ===
												1
													? 'text-time-best'
													: ''}"
											>
												{lapTime(row.lapTimeMs)}
											</Table.Cell>
											<Table.Cell
												class="w-24 whitespace-nowrap font-mono tabular-nums text-muted-foreground"
											>
												{row.position === 1
													? '-'
													: delta(row.distanceToWorldRecordMs)}
											</Table.Cell>
											{#each [0, 1, 2] as index}
												<Table.Cell
													class="w-24 whitespace-nowrap font-mono tabular-nums text-muted-foreground"
												>
													{row.splits[index] === undefined
														? '-'
														: lapTime(row.splits[index])}
												</Table.Cell>
											{/each}
											<Table.Cell
												class="whitespace-nowrap text-muted-foreground"
											>
												{#if row.createdAt}
													<DateTime value={row.createdAt} /> - {row.gameVersion}
												{:else}-{/if}
											</Table.Cell>
											<Table.Cell>
												{#if row.sprUrl}
													<Button
														variant="ghost"
														size="icon"
														href={row.sprUrl}
														aria-label="Download replay for {row.track} / {row.vehicle}"
													>
														<DownloadIcon />
													</Button>
												{:else}
													<span class="text-muted-foreground">-</span>
												{/if}
											</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</div>
					</TableFrame>
					<PaginationControls
						pagination={paged.pagination}
						label="combinations"
					/>
				{:else if rows.length}
					<Empty title="No matching combinations">
						<p>Try adjusting your search or completion filter.</p>
					</Empty>
				{:else}
					<Empty title="This ranking has no charts yet">
						<p>An operator has not selected the combinations it counts.</p>
					</Empty>
				{/if}
			</div>
		</Panel>
	</div>
{/if}
