<script lang="ts">
	import type { Snippet } from 'svelte';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import { page } from '$app/state';
	import { useSession } from '#lib/session.svelte.js';
	import ZincElement from './ZincElement.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';

	/**
	 * Every ZINC page's header: one background image, and ZINC's own
	 * navigation, so the section reads as its own place rather than a page of
	 * the main site.
	 *
	 * `hero` is the landing page's: its content is `children`, beside the large
	 * Zn tile, above the navigation. `bar` heads every other page: just the
	 * navigation, led by a mini tile linking to the landing page. The
	 * highlighted section names the page, so `title` is for screen readers.
	 */
	let {
		size = 'bar',
		title,
		children,
	}: {
		size?: 'hero' | 'bar';
		title?: string;
		children?: Snippet;
	} = $props();

	const session = useSession();
	const joinUrl = $derived(session.me.zinc_join_url);

	const sections = [
		{ href: '/zinc', label: 'Overview', match: ['/zinc'] },
		{ href: '/zinc/standings', label: 'Standings', match: ['/zinc/standings'] },
		{ href: '/zinc/races', label: 'Races', match: ['/zinc/races'] },
		{ href: '/zinc/events', label: 'Special events', match: ['/zinc/events'] },
		{
			href: '/zinc/about',
			label: 'About',
			match: ['/zinc/about', '/zinc/combos', '/zinc/vehicles', '/zinc/rules'],
		},
	];
	// Loaded by ZINC's layout; left out if they couldn't be.
	const figures = $derived(
		(
			[
				['racers', 'racer', 'racers'],
				['races', 'race', 'races'],
				['points', 'point', 'points'],
			] as const
		).flatMap(([key, one, many]) => {
			const value = page.data.zincFigures?.[key] as number | null | undefined;
			return value == null
				? []
				: [{ key, value, label: value === 1 ? one : many }];
		}),
	);
	const current = (match: string[]) =>
		match.some((href) =>
			href === '/zinc'
				? page.url.pathname === '/zinc'
				: page.url.pathname === href ||
					page.url.pathname.startsWith(`${href}/`),
		);
</script>

<header
	class="zinc-header dark relative isolate overflow-hidden border-b border-white/15 bg-zinc-950 text-white"
>
	<img
		src="/images/navigation/drivers.webp"
		alt=""
		class={[
			'absolute inset-0 -z-30 h-full w-full object-cover',
			size === 'hero'
				? 'object-[70%_center] opacity-55'
				: 'object-[70%_30%] opacity-30',
		]}
	/>
	<div
		class="absolute inset-0 -z-20 bg-linear-to-r from-zinc-950 via-zinc-950/90 to-zinc-950/35"
	></div>

	{#if size === 'hero'}
		<div
			class="absolute inset-x-0 bottom-0 -z-10 h-1/3 bg-linear-to-t from-zinc-950 to-transparent"
		></div>
		<div
			class="mx-auto grid w-full max-w-screen-2xl gap-6 px-4 py-6 md:grid-cols-[minmax(0,1fr)_auto] md:items-center md:px-6 md:py-8"
		>
			<div class="min-w-0">{@render children?.()}</div>
			<div class="hidden md:block"><ZincElement /></div>
		</div>
	{:else if title}
		<h1 class="sr-only">{title}</h1>
	{/if}

	<nav
		aria-label="ZINC"
		class={size === 'hero' ? 'border-t border-white/10 bg-zinc-950/60' : ''}
	>
		<div
			class="compact-band-row mx-auto flex w-full max-w-screen-2xl items-center gap-5 px-4 md:px-6"
		>
			{#if size === 'bar'}
				<!-- The mark says where you are, and takes you to ZINC's front page. -->
				<a
					href="/zinc"
					aria-label="ZINC overview"
					class="shrink-0 py-2 transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-brand-yellow"
				>
					<ZincElement size="mini" />
				</a>
			{/if}
			<ul class="flex min-w-0 gap-6 overflow-x-auto">
				{#each sections as section (section.href)}
					<li>
						<a
							href={section.href}
							aria-current={current(section.match) ? 'page' : undefined}
							class="racing-tab block border-b-2 border-transparent py-3 whitespace-nowrap text-white/70 transition-colors hover:text-white aria-[current=page]:border-brand-yellow aria-[current=page]:text-brand-yellow"
						>
							{section.label}
						</a>
					</li>
				{/each}
			</ul>
			{#if joinUrl || figures.length}
				<div class="ml-auto flex shrink-0 items-center gap-4 self-stretch">
					{#if joinUrl}
						<a
							href={joinUrl}
							class="racing-tab inline-flex shrink-0 items-center gap-1.5 border-b-2 border-transparent py-3 whitespace-nowrap text-white/70 transition-colors hover:text-white focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-brand-yellow"
						>
							Join server
							<ExternalLinkIcon class="size-3.5" aria-hidden="true" />
						</a>
					{/if}
					{#if figures.length}
						<!-- The site's record highlights, in ZINC's yellow, bleed to the
						     viewport's right edge. -->
						<div class="zinc-figures hidden shrink-0 self-stretch sm:flex">
							{#each figures as figure, index (figure.key)}
								<RecordHighlight
									title={figure.label}
									showTitle={false}
									compact
									flushEnd={index === figures.length - 1}
									class="content-center py-0 lg:w-auto lg:py-0 lg:pr-8 lg:pl-12"
								>
									<p class="flex items-baseline gap-1.5 whitespace-nowrap">
										<span class="zinc-figure">
											{figure.value.toLocaleString()}
										</span>
										<span class="racing-tab">{figure.label}</span>
									</p>
								</RecordHighlight>
							{/each}
						</div>
					{/if}
				</div>
			{/if}
		</div>
	</nav>
</header>

<style>
	.zinc-header {
		container-type: inline-size;
		--header-gutter: 1rem;
	}
	.zinc-figures {
		--header-bleed: calc(max(0px, (100cqw - 96rem) / 2) + var(--header-gutter));
	}
	@media (min-width: 48rem) {
		.zinc-header {
			--header-gutter: 1.5rem;
		}
	}
	@media (min-width: 40rem) {
		.zinc-figures :global(.record-highlight:last-child)::before {
			right: calc(-1 * var(--header-bleed));
		}
	}
	@media (min-width: 64rem) {
		/* Overlap the slants, as the highlights do on the home page. */
		.zinc-figures :global(.record-highlight + .record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
		.zinc-figures :global(.record-highlight:last-child)::before {
			clip-path: polygon(var(--highlight-slant) 0, 100% 0, 100% 100%, 0 100%);
		}
	}
	.zinc-figure {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: 1.5rem;
		font-weight: 700;
		font-style: italic;
		line-height: 1;
	}
</style>
