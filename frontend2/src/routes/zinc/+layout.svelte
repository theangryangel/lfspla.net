<script lang="ts">
	import type { Snippet } from 'svelte';
	import CornerRibbon from '#lib/components/app/CornerRibbon.svelte';

	let { children }: { children: Snippet } = $props();
</script>

<div class="relative min-w-0">
	<CornerRibbon label="Private Test / WIP" />
	{@render children()}
</div>
