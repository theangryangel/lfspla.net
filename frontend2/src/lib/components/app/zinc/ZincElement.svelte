<script lang="ts">
	/**
	 * ZINC's mark: zinc's periodic table tile, set at a slight tilt. `mini`
	 * fits a navigation bar: just the number and symbol. Yellow on dark, as on
	 * ZINC's own pages; black on a light page.
	 */
	let { size = 'large' }: { size?: 'large' | 'mini' } = $props();
</script>

<div
	class={[
		'zinc-element border-2 border-foreground bg-background/80 text-foreground dark:border-brand-yellow dark:text-brand-yellow',
		size === 'large' ? 'w-32 p-3' : 'w-10 px-1 py-0.5',
	]}
	aria-hidden="true"
>
	<span
		class={[
			'block font-mono',
			size === 'large' ? 'text-sm' : 'text-[0.5rem] leading-none',
		]}
	>
		30
	</span>
	<span
		class={[
			'block text-center font-bold',
			size === 'large' ? 'text-6xl leading-tight' : 'text-lg leading-none',
		]}
	>
		Zn
	</span>
	{#if size === 'large'}
		<span class="mt-1 block text-center text-xs font-semibold tracking-widest">
			ZINC
		</span>
	{/if}
</div>

<style>
	.zinc-element {
		transform: rotate(4deg);
	}
</style>
