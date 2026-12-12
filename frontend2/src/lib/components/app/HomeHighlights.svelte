<script lang="ts">
	import type { StatsResponse } from '#lib/api.js';
	import RecordHighlight from './RecordHighlight.svelte';

	let {
		stats,
		tiles = false,
	}: { stats: StatsResponse | null | undefined; tiles?: boolean } = $props();
	const highlights = $derived([
		{ label: 'Drivers', value: stats?.drivers, variant: 'purple' as const },
		{
			label: 'Hotlaps',
			value: stats?.validated_hotlaps,
			variant: 'cyan' as const,
		},
		{
			label: 'ZINC races',
			value: stats?.zinc_races,
			variant: 'yellow' as const,
		},
		{ label: 'Teams', value: stats?.teams, variant: 'neutral' as const },
	]);
</script>

<div
	class="home-highlights min-w-0 {tiles
		? 'grid h-full grid-cols-4'
		: 'flex h-full'}"
	data-tiles={tiles || undefined}
	aria-label="Community statistics"
>
	{#each highlights as stat, index (stat.label)}
		<RecordHighlight
			title={stat.label}
			variant={stat.variant}
			compact
			showTitle={false}
			flushEnd={index === highlights.length - 1}
			class={tiles
				? 'content-center px-3 py-2 lg:w-auto'
				: 'content-center px-3 py-2 lg:w-auto lg:px-8 lg:py-0'}
		>
			<p
				class="flex whitespace-nowrap {tiles
					? 'flex-col items-center gap-0.5'
					: 'items-baseline gap-x-1.5'}"
			>
				<span class="home-figure tabular-nums">
					{stat.value == null ? '-' : stat.value.toLocaleString()}
				</span>
				<span class="racing-tab">{stat.label}</span>
			</p>
		</RecordHighlight>
	{/each}
</div>

<style>
	.home-figure {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: 1.5rem;
		font-weight: 700;
		font-style: italic;
		line-height: 1;
	}
	.home-highlights:not([data-tiles])
		:global(.record-highlight + .record-highlight) {
		margin-left: calc(-1 * var(--highlight-slant));
	}
	.home-highlights:not([data-tiles])
		:global(.record-highlight:last-child)::before {
		right: -100vw;
	}
	.home-highlights[data-tiles] :global(.record-highlight)::before {
		clip-path: none;
	}
	.home-highlights[data-tiles] .home-figure {
		font-size: 1.5rem;
	}
	.home-highlights[data-tiles] .racing-tab {
		font-size: 0.875rem;
	}
</style>
