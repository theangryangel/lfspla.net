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
	{/if}
	{#if hotlap.raf?.url}
		<Button
			variant="ghost"
			size="sm"
			href={hotlap.raf.url}
			aria-label="Download {hotlap.player.display_name}'s RAF telemetry"
			title="Download RAF telemetry"
		>
			RAF
		</Button>
	{/if}
	{#if !hotlap.spr?.url && !hotlap.raf?.url}
		<span class="text-muted-foreground" title="No downloads available">-</span>
	{/if}
</div>
