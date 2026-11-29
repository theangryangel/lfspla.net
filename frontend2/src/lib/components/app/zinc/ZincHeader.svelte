<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import CornerRibbon from '#lib/components/app/CornerRibbon.svelte';
	import ZincElement from './ZincElement.svelte';

	/**
	 * Every ZINC page's header: one background image, and ZINC's own
	 * navigation, so the section reads as its own place rather than a page of
	 * the main site.
	 *
	 * `hero` is the landing page's: its content is `children`. `compact` heads
	 * every other page, with `title` and `children` as the subtitle,
	 * beside the Zn element, which links to the front page. The hero's element
	 * shows on wider screens only.
	 */
	let {
		size = 'compact',
		title,
		children,
	}: {
		size?: 'hero' | 'compact';
		title?: string;
		children?: Snippet;
	} = $props();

	const sections = [
		{ href: '/zinc', label: 'Overview' },
		{ href: '/zinc/standings', label: 'Standings' },
		{ href: '/zinc/races', label: 'Races' },
		{ href: '/zinc/fastest-laps', label: 'Fastest laps' },
	];
	const current = (href: string) =>
		href === '/zinc'
			? page.url.pathname === '/zinc'
			: page.url.pathname === href || page.url.pathname.startsWith(`${href}/`);
</script>

<header
	class="relative isolate overflow-hidden border-b border-white/15 text-white"
>
	<CornerRibbon />
	<img
		src="/images/navigation/drivers.webp"
		alt=""
		class={[
			'absolute inset-0 -z-30 h-full w-full object-cover opacity-55',
			size === 'hero' ? 'object-[70%_center]' : 'object-[70%_30%]',
		]}
	/>
	<div
		class="absolute inset-0 -z-20 bg-linear-to-r from-[#111113] via-[#111113]/90 to-[#111113]/35"
	></div>
	<div
		class="absolute inset-x-0 bottom-0 -z-10 h-1/3 bg-linear-to-t from-[#111113] to-transparent"
	></div>

	<div
		class={[
			'mx-auto grid w-full max-w-screen-2xl gap-8 px-4 md:px-6',
			size === 'hero'
				? 'py-10 md:grid-cols-[minmax(0,1fr)_auto] md:items-center md:py-14'
				: 'grid-cols-[minmax(0,1fr)_auto] items-center pt-5 pb-6',
		]}
	>
		{#if size === 'hero'}
			<div class="min-w-0">{@render children?.()}</div>
			<div class="hidden md:block"><ZincElement /></div>
		{:else}
			<div class="min-w-0 space-y-1">
				{#if title}<h1 class="racing-page-title">{title}</h1>{/if}
				{#if children}
					<div class="text-sm text-white/75">{@render children()}</div>
				{/if}
			</div>
			<!-- The mark says where you are, and takes you to ZINC's front page. -->
			<a
				href="/zinc"
				aria-label="ZINC overview"
				class="block transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-brand-yellow"
			>
				<ZincElement size="small" />
			</a>
		{/if}
	</div>

	<nav aria-label="ZINC" class="border-t border-white/10 bg-[#111113]/60">
		<ul
			class="mx-auto flex w-full max-w-screen-2xl gap-6 overflow-x-auto px-4 md:px-6"
		>
			{#each sections as section (section.href)}
				<li>
					<a
						href={section.href}
						aria-current={current(section.href) ? 'page' : undefined}
						class="racing-section-title block border-b-2 border-transparent py-3 text-sm whitespace-nowrap text-white/70 transition-colors hover:text-white aria-[current=page]:border-brand-yellow aria-[current=page]:text-brand-yellow"
					>
						{section.label}
					</a>
				</li>
			{/each}
		</ul>
	</nav>
</header>

