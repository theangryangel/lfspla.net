<script lang="ts">
	import type { Snippet } from 'svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';

	let { children }: { children: Snippet } = $props();
</script>

<aside
	aria-label="ZINC testing notice"
	class="dark border-y border-brand-yellow/25 bg-zinc-900 text-white/85"
>
	<div
		class="mx-auto flex max-w-screen-2xl items-start gap-2.5 px-4 py-2.5 text-sm md:px-6"
	>
		<TriangleAlertIcon
			class="mt-0.5 size-4 shrink-0 text-brand-yellow"
			aria-hidden="true"
		/>
		<p>
			<strong class="font-semibold text-brand-yellow">
				ZINC is in testing.
			</strong>
			Expect bugs, rule changes, and possible points or Safety Rating resets while
			we tune things.
		</p>
	</div>
</aside>
{@render children()}
