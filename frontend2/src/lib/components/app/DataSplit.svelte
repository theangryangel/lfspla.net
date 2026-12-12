<script lang="ts">
	import type { Snippet } from 'svelte';
	import { cn } from '#lib/utils.js';
	let {
		class: className,
		children,
		secondary,
		balanced = false,
		secondaryLabelledBy,
	}: {
		class?: string;
		children: Snippet;
		secondary: Snippet;
		balanced?: boolean;
		secondaryLabelledBy: string;
	} = $props();
</script>

<div
	class={cn(
		'racing-data grid min-w-0 items-start gap-6',
		balanced ? 'xl:grid-cols-2' : 'xl:grid-cols-[minmax(0,1fr)_24rem]',
		className,
	)}
>
	<div class="min-w-0">{@render children()}</div>
	<aside
		class="min-w-0 border-t bg-card/60 px-4 pb-4 pt-4 xl:border-t-0 xl:border-l xl:pt-0"
		aria-labelledby={secondaryLabelledBy}
	>
		{@render secondary()}
	</aside>
</div>
