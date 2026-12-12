<script lang="ts">
	import type { Snippet } from 'svelte';
	let {
		label,
		as = 'header',
		compact = false,
		children,
		highlight,
	}: {
		label: string;
		/** `section` when stacked as one of several bands, as on a profile. */
		as?: 'header' | 'section';
		compact?: boolean;
		children?: Snippet;
		highlight?: Snippet;
	} = $props();
</script>

<svelte:element
	this={as}
	class="page-identity relative border-b bg-card text-card-foreground"
	aria-label={label}
>
	<div
		class="mx-auto grid w-full max-w-screen-2xl items-stretch gap-x-8 px-4 md:px-6"
		class:lg:grid-cols-[minmax(0,1fr)_auto]={!!children && !!highlight}
		class:compact-band-row={compact}
	>
		{#if children}<div
				class="flex min-w-0 flex-col justify-center py-3 {compact
					? 'lg:py-0'
					: 'lg:py-4'}"
			>
				{@render children()}
			</div>{/if}
		{#if highlight}<div class="identity-highlights grid min-w-0 pb-4 lg:pb-0">
				{@render highlight()}
			</div>{/if}
	</div>
</svelte:element>

<style>
	.page-identity {
		container-type: inline-size;
		--identity-gutter: 1rem;
	}
	.identity-highlights {
		--identity-bleed: calc(
			max(0px, (100cqw - 96rem) / 2) + var(--identity-gutter)
		);
	}
	.identity-highlights :global(.record-highlight) {
		align-content: center;
	}
	@media (min-width: 48rem) {
		.page-identity {
			--identity-gutter: 1.5rem;
		}
	}
	@media (min-width: 64rem) {
		/* Let the final desktop surface reach the header edge. */
		.identity-highlights :global(.record-highlight:last-child)::before {
			right: calc(-1 * var(--identity-bleed));
			clip-path: polygon(var(--highlight-slant) 0, 100% 0, 100% 100%, 0 100%);
		}
	}
</style>
