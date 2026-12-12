<script lang="ts">
	import type { Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import Fade from 'embla-carousel-fade';
	import emblaCarouselSvelte from 'embla-carousel-svelte';
	import type { EmblaCarouselType } from 'embla-carousel';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { Button } from '#lib/components/ui/button/index.js';

	let {
		id,
		label,
		slides,
		slideContent,
	}: {
		id: string;
		label: string;
		slides: { id?: string; title: string; content?: Snippet }[];
		slideContent?: Snippet<[number]>;
	} = $props();

	let api = $state<EmblaCarouselType>();
	let selected = $state(0);
	let canScrollPrev = $state(false);
	let canScrollNext = $state(false);
	const reducedMotion = new MediaQuery(
		'(prefers-reduced-motion: reduce)',
		true,
	);
	const plugins = [Fade()];

	function sync() {
		if (!api) return;
		selected = api.selectedScrollSnap();
		canScrollPrev = api.canScrollPrev();
		canScrollNext = api.canScrollNext();
	}

	function init(event: CustomEvent<EmblaCarouselType>) {
		api = event.detail;
		api.on('select', sync).on('reInit', sync);
		sync();
	}
</script>

<section
	class="relative min-w-0 bg-card"
	aria-roledescription="carousel"
	aria-label={label}
>
	<div
		class="min-w-0 flex-1 overflow-hidden"
		use:emblaCarouselSvelte={{ options: { loop: true }, plugins }}
		onemblaInit={init}
	>
		<div id={`${id}-slides`} class="flex h-full touch-pan-y touch-pinch-zoom">
			{#each slides as slide, index (slide.id ?? slide.title)}
				<div
					class="grid min-w-0 flex-[0_0_100%]"
					role="group"
					aria-roledescription="slide"
					aria-label={`${index + 1} of ${slides.length}: ${slide.title}`}
					inert={index !== selected}
				>
					{#if slideContent}{@render slideContent(
							index,
						)}{:else if slide.content}{@render slide.content()}{/if}
				</div>
			{/each}
		</div>
	</div>
	{#if slides.length > 1}
		<Button
			variant="ghost"
			size="icon"
			class="absolute top-1/2 left-1 z-10 -translate-y-1/2 active:-translate-y-1/2! bg-transparent text-foreground hover:bg-foreground/10 dark:hover:bg-foreground/10"
			aria-label={`Previous slide in ${label}`}
			aria-controls={`${id}-slides`}
			disabled={!canScrollPrev}
			onclick={() => api?.scrollPrev(reducedMotion.current)}
		>
			<ChevronLeftIcon />
		</Button>
		<Button
			variant="ghost"
			size="icon"
			class="absolute top-1/2 right-1 z-10 -translate-y-1/2 active:-translate-y-1/2! bg-transparent text-foreground hover:bg-foreground/10 dark:hover:bg-foreground/10"
			aria-label={`Next slide in ${label}`}
			aria-controls={`${id}-slides`}
			disabled={!canScrollNext}
			onclick={() => api?.scrollNext(reducedMotion.current)}
		>
			<ChevronRightIcon />
		</Button>
	{/if}
	<p class="sr-only" aria-live="polite" aria-atomic="true">
		{slides[selected]?.title}, slide {selected + 1} of {slides.length}
	</p>
</section>
