<script lang="ts">
	import type { Snippet } from 'svelte';
	/**
	 * Label and value rows, ruled like a table: a summary that reads at a
	 * glance in a narrow column.
	 */
	let {
		facts,
		label,
	}: {
		facts: { label: string; value: string | Snippet; title?: string }[];
		label?: string;
	} = $props();
</script>

<dl class="divide-y border-y text-sm" aria-label={label}>
	{#each facts as fact (fact.label)}
		<div class="flex items-baseline justify-between gap-4 px-1 py-2.5">
			<dt class="text-muted-foreground" title={fact.title}>{fact.label}</dt>
			<dd class="min-w-0 text-right font-semibold tabular-nums">
				{#if typeof fact.value === 'string'}
					{fact.value}
				{:else}
					{@render fact.value()}
				{/if}
			</dd>
		</div>
	{/each}
</dl>
