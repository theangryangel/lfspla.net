<script lang="ts">
	import { MediaQuery } from 'svelte/reactivity';
	import PauseIcon from '@lucide/svelte/icons/pause';
	import PlayIcon from '@lucide/svelte/icons/play';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import type { SpotlightResponse } from '#lib/api.js';
	import { lapTime } from '#lib/format.js';

	let { spotlights }: { spotlights: SpotlightResponse[] } = $props();
	let index = $state(0);
	let hovered = $state(false);
	let focused = $state(false);
	const reducedMotion = new MediaQuery(
		'(prefers-reduced-motion: reduce)',
		true,
	);
	let paused = $derived(reducedMotion.current);
	const current = $derived(spotlights[index % spotlights.length]);
	const content = $derived(current?.content);
	const href = $derived(
		content?.type === 'driver'
			? `/drivers/${encodeURIComponent(content.player.lfs_username)}`
			: content?.type === 'combo'
				? `/hotlaps/${encodeURIComponent(content.chart.era_id)}/charts/${encodeURIComponent(content.chart.track.code)}/${encodeURIComponent(content.chart.vehicle.code)}`
				: '/hotlaps',
	);
	const name = $derived(
		content?.type === 'driver'
			? content.player.display_name
			: content?.type === 'combo'
				? `${content.chart.track.code} / ${content.chart.vehicle.code}`
				: '',
	);
	const figure = $derived(
		current?.milliseconds
			? `+${lapTime(current.highlight_value)}`
			: current?.percentage
				? `${(current.highlight_value / 100).toLocaleString(undefined, { maximumFractionDigits: 2 })}%`
				: current?.highlight_value.toLocaleString(),
	);
	const detail = $derived(
		current?.id === 'be-the-first'
			? 'No laps recorded'
			: `${figure} ${current?.highlight_label.toLowerCase()}`,
	);
	const label = $derived(
		current?.title.toLowerCase().includes('hotlap')
			? current.title
			: `${current?.title} hotlaps`,
	);
	function step(direction: -1 | 1) {
		paused = true;
		index = (index + direction + spotlights.length) % spotlights.length;
	}

	$effect(() => {
		const count = spotlights.length;
		if (count < 2 || paused || hovered || focused) return;
		const timer = setInterval(() => {
			if (!document.hidden) index = (index + 1) % count;
		}, 9000);
		return () => clearInterval(timer);
	});
</script>

<div
	class="flex h-full min-w-0 items-center gap-3 text-sm"
	role="region"
	aria-label="Community spotlight"
	onpointerenter={() => (hovered = true)}
	onpointerleave={() => (hovered = false)}
	onfocusin={() => (focused = true)}
	onfocusout={(event) => {
		if (
			!(event.relatedTarget instanceof Node) ||
			!event.currentTarget.contains(event.relatedTarget)
		)
			focused = false;
	}}
>
	{#if current}
		<a
			{href}
			class="min-w-0 flex-1 truncate hover:underline focus-visible:outline-2 focus-visible:outline-ring"
			title={`${label}: ${name} ${detail}`}
		>
			<span class="text-muted-foreground">{label}:</span>
			<strong class="font-semibold">{name}</strong>
			<span class="text-muted-foreground"> {detail}</span>
		</a>
	{:else}
		<span class="truncate text-muted-foreground">
			Community spotlights unavailable.
		</span>
	{/if}
	{#if spotlights.length > 1}
		<button
			type="button"
			class="flex size-8 shrink-0 cursor-pointer items-center justify-center text-muted-foreground hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
			aria-label="Previous community spotlight"
			onclick={() => step(-1)}
		>
			<ChevronLeftIcon class="size-4" aria-hidden="true" />
		</button>
		<button
			type="button"
			class="flex size-8 shrink-0 cursor-pointer items-center justify-center text-muted-foreground hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
			aria-label={paused ? 'Resume spotlight ticker' : 'Pause spotlight ticker'}
			aria-pressed={paused}
			onclick={() => (paused = !paused)}
		>
			{#if paused}<PlayIcon
					class="size-3.5"
					aria-hidden="true"
				/>{:else}<PauseIcon class="size-3.5" aria-hidden="true" />{/if}
		</button>
		<button
			type="button"
			class="flex size-8 shrink-0 cursor-pointer items-center justify-center text-muted-foreground hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
			aria-label="Next community spotlight"
			onclick={() => step(1)}
		>
			<ChevronRightIcon class="size-4" aria-hidden="true" />
		</button>
	{/if}
</div>
