<script lang="ts">
	import type { Snippet } from 'svelte';

	/**
	 * One "of the moment" card: a driver, team or country picked out on the
	 * front page. Styled after the Zn tile, numbered like an element. Without
	 * `children` it's a placeholder, marked as coming soon.
	 */
	let {
		number,
		label,
		children,
	}: {
		number: number;
		label: string;
		children?: Snippet;
	} = $props();
</script>

<article
	class={[
		'relative flex min-h-28 flex-col justify-between gap-3 border-2 bg-card p-4',
		children ? 'border-brand-yellow' : 'border-dashed border-border',
	]}
>
	<header class="flex items-start justify-between gap-3">
		<h3 class="racing-section-title text-sm text-muted-foreground">{label}</h3>
		<span class="font-mono text-sm font-semibold text-amber-700 dark:text-brand-yellow">
			{String(number).padStart(2, '0')}
		</span>
	</header>
	{#if children}
		{@render children()}
	{:else}
		<p class="zinc-spotlight-name text-foreground/20">To be decided</p>
	{/if}
</article>

<style>
	.zinc-spotlight-name {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: 2rem;
		font-weight: 700;
		font-style: italic;
		line-height: 1;
	}
</style>
