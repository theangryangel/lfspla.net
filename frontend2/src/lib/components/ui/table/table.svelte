<script lang="ts">
	import { cn, type WithElementRef } from '#lib/utils.js';
	import type { HTMLTableAttributes } from 'svelte/elements';

	let {
		ref = $bindable(null),
		class: className,
		children,
		...restProps
	}: WithElementRef<HTMLTableAttributes> = $props();

	let container = $state<HTMLDivElement | null>(null);
	let fadeStart = $state(false);
	let fadeEnd = $state(false);

	function updateFade() {
		if (!container) return;
		const { scrollLeft, scrollWidth, clientWidth } = container;
		const overflow = scrollWidth - clientWidth > 1;
		fadeStart = overflow && scrollLeft > 1;
		fadeEnd = overflow && scrollLeft + clientWidth < scrollWidth - 1;
	}

	$effect(() => {
		const el = container;
		if (!el) return;
		updateFade();
		const observer = new ResizeObserver(updateFade);
		observer.observe(el);
		if (ref) observer.observe(ref);
		return () => observer.disconnect();
	});
</script>

<div
	bind:this={container}
	data-slot="table-container"
	onscroll={updateFade}
	style:--table-fade-s={fadeStart ? '2rem' : '0px'}
	style:--table-fade-e={fadeEnd ? '2rem' : '0px'}
	class={[
		'relative w-full overflow-x-auto',
		(fadeStart || fadeEnd) && 'table-scroll-fade',
	]}
>
	<table
		bind:this={ref}
		data-slot="table"
		class={cn('w-full caption-bottom text-sm', className)}
		{...restProps}
	>
		{@render children?.()}
	</table>
</div>

<style>
	.table-scroll-fade {
		-webkit-mask-image: linear-gradient(
			to right,
			transparent 0,
			#000 var(--table-fade-s, 0px),
			#000 calc(100% - var(--table-fade-e, 0px)),
			transparent 100%
		);
		mask-image: linear-gradient(
			to right,
			transparent 0,
			#000 var(--table-fade-s, 0px),
			#000 calc(100% - var(--table-fade-e, 0px)),
			transparent 100%
		);
	}
</style>
