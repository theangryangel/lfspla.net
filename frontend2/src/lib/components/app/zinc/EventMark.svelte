<script lang="ts">
	import RouteIcon from '@lucide/svelte/icons/route';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import CoffeeIcon from '@lucide/svelte/icons/coffee';
	import type { EventKind } from '#lib/api.js';

	let { kind, compact = false }: { kind: EventKind; compact?: boolean } =
		$props();
</script>

<div class="event-mark" class:compact data-kind={kind} aria-hidden="true">
	{#if kind === 'shortcut'}
		<RouteIcon
			class={compact ? 'size-5' : 'size-7 sm:size-9'}
			strokeWidth={1.6}
		/>
	{:else if kind === 'precision'}
		<TimerIcon
			class={compact ? 'size-5' : 'size-7 sm:size-9'}
			strokeWidth={1.6}
		/>
	{:else}
		<CoffeeIcon
			class={compact ? 'size-5' : 'size-7 sm:size-9'}
			strokeWidth={1.6}
		/>
	{/if}
</div>

<style>
	.event-mark {
		--event-colour: var(--primary);
		display: grid;
		place-items: center;
		width: 5rem;
		height: 5rem;
		flex-shrink: 0;
		color: var(--event-colour);
	}
	.event-mark.compact {
		width: 1.5rem;
		height: 1.5rem;
	}
	.event-mark[data-kind='precision'] {
		--event-colour: oklch(0.54 0.23 293);
	}
	.event-mark[data-kind='idle'] {
		--event-colour: var(--muted-foreground);
	}
	:global(.dark) .event-mark {
		color: color-mix(in srgb, var(--event-colour) 65%, white);
	}
	@media (width < 40rem) {
		.event-mark {
			width: 3.5rem;
			height: 3.5rem;
		}
	}
</style>
