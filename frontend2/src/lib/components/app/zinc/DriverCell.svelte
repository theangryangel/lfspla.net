<script lang="ts">
	import Flag from '#lib/components/app/Flag.svelte';
	import type { PlayerSummary } from '#lib/api.js';
	import { driverHref } from '#lib/zinc.js';

	let { player }: { player: PlayerSummary } = $props();
</script>

<a
	href={driverHref(player.lfs_username)}
	class="flex w-fit min-w-0 max-w-full items-center gap-2 font-semibold hover:underline"
>
	{#if player.flag_code || player.country_code}
		<Flag
			code={player.flag_code}
			fallback={player.country_code}
			class="shrink-0"
		/>
	{/if}
	<span class="truncate">{player.display_name}</span>
</a>
