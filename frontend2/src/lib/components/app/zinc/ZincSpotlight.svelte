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
		'relative flex min-h-44 flex-col justify-between gap-4 border-2 bg-white/[0.03] p-4',
		children ? 'border-brand-yellow' : 'border-dashed border-white/20',
	]}
>
	<header class="flex items-start justify-between gap-3">
		<h3 class="racing-section-title text-sm text-white/70">{label}</h3>
		<span class="font-mono text-sm text-brand-yellow">
			{String(number).padStart(2, '0')}
		</span>
	</header>
	{#if children}
		{@render children()}
	{:else}
		<div class="space-y-1">
			<p class="zinc-spotlight-name text-white/25">To be decided</p>
			<p
				class="text-xs font-semibold tracking-widest text-brand-yellow/80 uppercase"
			>
				Coming soon
			</p>
		</div>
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
