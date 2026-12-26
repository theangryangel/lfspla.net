<script lang="ts">
	import DownloadIcon from '@lucide/svelte/icons/download';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { Hotlap } from '#lib/api.js';
	let { hotlap }: { hotlap: Hotlap } = $props();
</script>

<div class="flex items-center gap-1">
	{#if hotlap.spr?.url}
		<Button
			variant="ghost"
			size="icon-sm"
			href={hotlap.spr.url}
			aria-label="Download {hotlap.player.display_name}'s replay"
			title="Download SPR replay"
		>
			<DownloadIcon />
		</Button>
	{:else}
		<span class="text-muted-foreground" title="No downloads available">-</span>
	{/if}
</div>
