<script lang="ts">
	import type { EraStatsResponse } from '#lib/api.js';
	import RecordHighlight from './RecordHighlight.svelte';
	let {
		stats = null,
		tiles = false,
		class: className = '',
	}: {
		stats?: EraStatsResponse | null;
		tiles?: boolean;
		class?: string;
	} = $props();
	const highlights = $derived([
		{
			label: 'Hotlaps',
			value: stats?.validated_hotlaps,
			variant: 'cyan' as const,
		},
		{ label: 'Rankings', value: stats?.rankings, variant: 'purple' as const },
		{ label: 'Charts', value: stats?.charts, variant: 'yellow' as const },
	]);
</script>

<div
	class="era-highlights min-w-0 items-stretch {className}"
	data-tiles={tiles || undefined}
>
	{#each highlights as stat, index (stat.label)}
		<RecordHighlight
			title={stat.label}
			variant={stat.variant}
			showTitle={false}
			compact
			flushEnd={index === highlights.length - 1}
			class={tiles
				? 'content-center px-3 py-2 lg:w-auto'
				: 'content-center px-3 py-2 lg:w-auto lg:px-7 lg:py-0'}
		>
			<p
				class="flex items-baseline gap-x-1.5 {tiles
					? 'flex-wrap justify-center'
					: 'whitespace-nowrap'}"
			>
				<span class="era-figure tabular-nums">
					{stat.value == null ? '-' : stat.value.toLocaleString()}
				</span>
				<span class="racing-tab">{stat.label}</span>
			</p>
		</RecordHighlight>
	{/each}
</div>

<style>
	.era-highlights {
		--header-bleed: calc(
			max(0px, (100cqw - 96rem) / 2) + var(--section-bar-gutter, 1rem)
		);
	}
	.era-highlights:not([data-tiles]) :global(.record-highlight:last-child)::before {
		right: calc(-1 * var(--header-bleed));
	}
	.era-highlights[data-tiles] :global(.record-highlight)::before {
		clip-path: none;
	}
	@media (min-width: 64rem) {
		.era-highlights:not([data-tiles])
			:global(.record-highlight + .record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
	.era-figure {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: 1.5rem;
		font-weight: 700;
		font-style: italic;
		line-height: 1;
	}
</style>
