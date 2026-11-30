<script lang="ts">
	import { AreaChart } from 'layerchart';
	import { scaleUtc } from 'd3-scale';
	import { useApi, type MonthlyLapCountResponse } from '#lib/api.js';
	import FindChartButton from './FindChartButton.svelte';
	import Empty from './Empty.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	let { era, refreshKey }: { era: string; refreshKey?: unknown } = $props();
	const api = useApi();
	let months = $state<MonthlyLapCountResponse[] | null>(null);
	let failed = $state(false);
	let retry = $state(0);
	$effect(() => {
		const controller = new AbortController();
		const eraId = era;
		void refreshKey;
		void retry;
		months = null;
		failed = false;
		api.eras
			.getEraActivity({ era: eraId }, { abortSignal: controller.signal })
			.then((result) => {
				if (!controller.signal.aborted) months = result.items;
			})
			.catch(() => {
				if (!controller.signal.aborted) failed = true;
			});
		return () => controller.abort();
	});
	const points = $derived(
		(months ?? []).map((row) => ({
			date: new Date(`${row.month}T00:00:00Z`),
			count: row.validated_laps,
		})),
	);
	const total = $derived(points.reduce((sum, row) => sum + row.count, 0));
	const monthFormat = new Intl.DateTimeFormat(undefined, {
		month: 'short',
		year: 'numeric',
		timeZone: 'UTC',
	});
	const dateLabel = (value: Date | number) => monthFormat.format(value);
</script>

<section
	id="lap-activity"
	class="racing-data min-w-0 space-y-3"
	aria-labelledby="lap-activity-title"
>
	<div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
		<div class="space-y-1">
			<h2 id="lap-activity-title" class="racing-section-title">
				Laps over time
			</h2>
			<p class="text-sm text-muted-foreground">
				Validated laps by submission month.
			</p>
		</div>
		<FindChartButton />
	</div>
	{#if failed}<Empty title="Lap activity unavailable">
			<Button variant="outline" onclick={() => retry++}>Try again</Button>
		</Empty>
	{:else if !months}<p
			class="py-10 text-center text-sm text-muted-foreground"
			role="status"
		>
			Loading lap activity...
		</p>
	{:else if points.length === 0}<Empty title="No validated laps yet" />
	{:else}
		<div
			class="h-52 min-w-0"
			role="img"
			aria-label={`${total.toLocaleString()} validated laps between ${dateLabel(points[0].date)} and ${dateLabel(points.at(-1)!.date)}`}
		>
			<AreaChart
				data={points}
				x="date"
				y="count"
				xScale={scaleUtc()}
				yDomain={[0, null]}
				series={[
					{
						key: 'count',
						label: 'Validated laps',
						value: 'count',
						color: 'var(--primary)',
					},
				]}
				points={points.length === 1}
				props={{
					xAxis: {
						format: dateLabel,
						ticks: points.length < 6 ? points.map((point) => point.date) : 5,
						tickOcclusion: { priority: 'start-end' },
					},
					yAxis: {
						ticks: 4,
						format: (value: number) =>
							Number.isInteger(value) ? value.toLocaleString() : '',
					},
					tooltip: { header: { format: dateLabel } },
					area: { fillOpacity: 0.15 },
				}}
			/>
		</div>
		<details class="text-sm text-muted-foreground">
			<summary class="w-fit cursor-pointer hover:text-foreground">
				Monthly counts ({total.toLocaleString()} laps)
			</summary>
			<dl
				class="mt-2 grid grid-cols-2 gap-x-6 gap-y-1 sm:grid-cols-4 lg:grid-cols-6"
			>
				{#each points as point (point.date.getTime())}<div
						class="flex justify-between gap-3"
					>
						<dt>{dateLabel(point.date)}</dt>
						<dd class="tabular-nums">{point.count.toLocaleString()}</dd>
					</div>{/each}
			</dl>
		</details>
	{/if}
</section>
