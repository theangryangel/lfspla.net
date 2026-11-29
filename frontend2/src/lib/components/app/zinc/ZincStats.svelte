<script lang="ts">
	/**
	 * ZINC's headline numbers, big. A figure without a value yet shows a dash
	 * and says so.
	 */
	let {
		figures,
	}: {
		figures: { label: string; value: number | null }[];
	} = $props();
</script>

<dl
	class="grid grid-cols-1 border-y border-white/10 sm:grid-cols-3 sm:divide-x sm:divide-white/10"
>
	{#each figures as figure (figure.label)}
		<div class="px-4 py-5 md:px-6">
			<dt class="racing-section-title text-sm text-white/60">{figure.label}</dt>
			<dd class="zinc-figure text-brand-yellow">
				{#if figure.value === null}
					<span class="text-white/30" title="Coming soon">-</span>
				{:else}
					{figure.value.toLocaleString()}
				{/if}
			</dd>
		</div>
	{/each}
</dl>

<style>
	.zinc-figure {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: clamp(2.75rem, 6vw, 4rem);
		font-weight: 700;
		font-style: italic;
		line-height: 1;
		letter-spacing: -0.02em;
	}
</style>
