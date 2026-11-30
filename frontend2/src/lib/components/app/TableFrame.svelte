<script lang="ts">
	import type { Snippet } from 'svelte';
	import { cn } from '#lib/utils.js';

	let {
		class: className,
		appearance = 'default',
		padded = true,
		children,
	}: {
		class?: string;
		appearance?: 'default' | 'data';
		padded?: boolean;
		children: Snippet;
	} = $props();
</script>

<div
	data-slot="table-frame"
	class={cn(
		'overflow-hidden text-card-foreground',
		appearance === 'data'
			? 'racing-data rounded-none border-y bg-background'
			: 'rounded-xl bg-card ring-1 ring-foreground/10',
		padded &&
			'[&_th:first-child]:pl-4 [&_td:first-child]:pl-4 [&_th:last-child]:pr-4 [&_td:last-child]:pr-4',
		className,
	)}
>
	{@render children()}
</div>
