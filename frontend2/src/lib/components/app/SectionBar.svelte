<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';

	/**
	 * A section's navigation, where it has pages to move between: its mark
	 * (such as "0.8C Hotlaps"), its pages with the current one underlined, and
	 * its actions, in one thin row. Without a mark, it runs along the bottom of
	 * a section's hero, which already names it. Pages under a bar need no
	 * title block of their own.
	 */
	type Item = {
		label: string;
		href: string;
		/** Highlight only on `href` itself, not the pages below it. */
		exact?: boolean;
		/** Whether it's the current one, for items told apart by more than the path. */
		current?: boolean;
		/** Keep the scroll position: a view of the same page, not a new one. */
		noscroll?: boolean;
	};

	let {
		label,
		items = [],
		mark,
		actions,
		class: className = '',
		compact = false,
	}: {
		label: string;
		items?: Item[];
		mark?: Snippet;
		actions?: Snippet;
		class?: string;
		compact?: boolean;
	} = $props();

	const current = (item: Item) =>
		item.current ??
		(item.exact
			? page.url.pathname === item.href
			: page.url.pathname === item.href ||
				page.url.pathname.startsWith(`${item.href}/`));
</script>

<nav aria-label={label} class="section-bar border-b bg-card {className}">
	<div
		class="mx-auto flex w-full max-w-screen-2xl flex-wrap items-center gap-x-6 gap-y-2 px-4 md:flex-nowrap md:px-6"
		class:compact-band-row={compact}
	>
		{#if mark}<div class="min-w-0 flex-1 py-2 md:flex-none">
				{@render mark()}
			</div>{/if}
		{#if items.length}
			<ul
				class={[
					'-mb-px flex min-w-0 gap-6 overflow-x-auto md:w-auto md:flex-1',
					// Narrow screens: with a mark, the links take their own row
					// beneath it and the actions; without one, they lead.
					mark ? 'order-last w-full md:order-none' : 'flex-1',
				]}
			>
				{#each items as item (item.href)}
					<li>
						<a
							href={item.href}
							aria-current={current(item) ? 'page' : undefined}
							data-sveltekit-reset={item.noscroll ? 'false' : undefined}
							class="racing-tab block border-b-2 border-transparent py-3 whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground aria-[current=page]:border-brand-yellow aria-[current=page]:text-foreground"
						>
							{item.label}
						</a>
					</li>
				{/each}
			</ul>
		{/if}
		{#if actions}
			<div class="ml-auto flex shrink-0 items-center gap-2 self-stretch">
				{@render actions()}
			</div>
		{/if}
	</div>
</nav>

<style>
	.section-bar {
		container-type: inline-size;
		--section-bar-gutter: 1rem;
	}
	@media (min-width: 48rem) {
		.section-bar {
			--section-bar-gutter: 1.5rem;
		}
	}
</style>
