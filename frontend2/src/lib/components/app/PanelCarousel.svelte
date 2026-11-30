<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import emblaCarouselSvelte from 'embla-carousel-svelte';
	import Fade from 'embla-carousel-fade';
	import type { EmblaCarouselType } from 'embla-carousel';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import PauseIcon from '@lucide/svelte/icons/pause';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { Button } from '#lib/components/ui/button/index.js';
	import Panel from './Panel.svelte';

	let {
		id,
		label,
		title,
		slides,
		slideContent,
		autoplayStep = 0,
	}: {
		id: string;
		label: string;
		title?: string;
		slides: { id?: string; title: string; content?: Snippet }[];
		slideContent?: Snippet<[number]>;
		autoplayStep?: number;
	} = $props();

	let api = $state<EmblaCarouselType>();
	let selected = $state(0);
	let canScrollPrev = $state(false);
	let canScrollNext = $state(false);
	let paused = $state(false);
	let hovering = $state(false);
	let focused = $state(false);
	const reducedMotion = new MediaQuery(
		'(prefers-reduced-motion: reduce)',
		true,
	);
	const plugins = [Fade()];

	// The homepage alternates ticks between panes so their fades never coincide.
	$effect(() => {
		const step = autoplayStep;
		if (!step) return;
		untrack(() => {
			if (
				!api ||
				slides.length < 2 ||
				paused ||
				hovering ||
				focused ||
				document.hidden ||
				jump()
			)
				return;
			api.scrollNext();
		});
	});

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

	function jump() {
		return reducedMotion.current;
	}
</script>

<section
	class="flex min-w-0 flex-col"
	aria-roledescription="carousel"
	aria-label={label}
	onpointerenter={() => (hovering = true)}
	onpointerleave={() => (hovering = false)}
	onfocusin={() => (focused = true)}
	onfocusout={(event) =>
		(focused = event.currentTarget.contains(
			event.relatedTarget as Node | null,
		))}
>
	<Panel
		title={title ?? slides[selected]?.title ?? label}
		titleId={`${id}-title`}
		appearance="data"
		surface={false}
		flush
		stretch
	>
		{#snippet action()}
			<div
				class="ml-auto flex shrink-0 items-center gap-1 text-muted-foreground"
			>
				{#if slides.length > 1}
					<Button
						variant="ghost"
						size="icon"
						aria-label={`${paused ? 'Resume' : 'Pause'} autoplay in ${label}`}
						aria-pressed={paused}
						onclick={() => (paused = !paused)}
					>
						{#if paused}<PlayIcon />{:else}<PauseIcon />{/if}
					</Button>
				{/if}
				<Button
					variant="outline"
					size="icon"
					aria-label={`Previous slide in ${label}`}
					aria-controls={`${id}-slides`}
					disabled={slides.length < 2 || !canScrollPrev}
					onclick={() => api?.scrollPrev(jump())}
				>
					<ChevronLeftIcon />
				</Button>
				<Button
					variant="outline"
					size="icon"
					aria-label={`Next slide in ${label}`}
					aria-controls={`${id}-slides`}
					disabled={slides.length < 2 || !canScrollNext}
					onclick={() => api?.scrollNext(jump())}
				>
					<ChevronRightIcon />
				</Button>
			</div>
		{/snippet}
		<div
			class="min-h-0 flex-1 overflow-hidden border-t border-border"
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
						{#if slideContent}
							{@render slideContent(index)}
						{:else if slide.content}
							{@render slide.content()}
						{/if}
					</div>
				{/each}
			</div>
		</div>
		<p
			class="sr-only"
			aria-live={paused || focused || hovering ? 'polite' : 'off'}
			aria-atomic="true"
		>
			{slides[selected]?.title}, slide {selected + 1} of {slides.length}
		</p>
	</Panel>
</section>
