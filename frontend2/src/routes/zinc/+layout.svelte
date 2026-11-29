<script lang="ts">
	import { BitsConfig } from 'bits-ui';
	import type { Snippet } from 'svelte';

	let { children }: { children: Snippet } = $props();
</script>

<!--
	ZINC is always dark, whatever the site theme. Dark mode is "inside a .dark
	element", so this wrapper is enough for everything it contains. Popovers and
	select menus portal out of the page, so they're sent here too, to stay inside
	it.
-->
<div
	class="dark flex w-full min-w-0 flex-1 flex-col bg-[#111113] text-foreground"
>
	<BitsConfig defaultPortalTo="#zinc-portal">
		{@render children()}
	</BitsConfig>
	<div id="zinc-portal"></div>
</div>
