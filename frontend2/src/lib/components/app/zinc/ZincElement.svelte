<script lang="ts">
	/** ZINC's mark: zinc's periodic table tile, set at a slight tilt. */
	let { size = 'large' }: { size?: 'large' | 'small' } = $props();
</script>

<div
	class={[
		'zinc-element border-2 border-brand-yellow bg-[#111113]/80 text-brand-yellow',
		size === 'large' ? 'w-52 p-5' : 'w-24 p-2',
	]}
	aria-hidden="true"
>
	<span class={['block font-mono', size === 'large' ? 'text-lg' : 'text-xs']}>
		30
	</span>
	<span
		class={[
			'block text-center font-bold leading-tight',
			size === 'large' ? 'text-8xl' : 'text-4xl',
		]}
	>
		Zn
	</span>
	<span
		class={[
			'block text-center font-semibold tracking-widest',
			size === 'large' ? 'mt-2 text-sm' : 'mt-1 text-[0.6rem]',
		]}
	>
		ZINC
	</span>
</div>

<style>
	.zinc-element {
		transform: rotate(4deg);
	}
</style>
