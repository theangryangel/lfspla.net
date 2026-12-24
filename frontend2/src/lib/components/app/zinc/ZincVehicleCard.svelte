<script lang="ts">
	import type { ZincCatalogueVehicle } from '#lib/api.js';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import ZincVehicleBadges from '#lib/components/app/zinc/ZincVehicleBadges.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';

	let {
		entry,
		showClass = false,
	}: {
		entry: ZincCatalogueVehicle;
		showClass?: boolean;
	} = $props();
</script>

<article
	class="flex h-full min-w-0 flex-col overflow-hidden rounded-sm border bg-card text-card-foreground"
>
	<Thumbnail src={entry.vehicle.image?.url} />
	<div class="flex flex-1 flex-col gap-3 p-3 text-sm">
		<div>
			<p class="break-words text-sm font-medium">
				{entry.vehicle.name}
			</p>
			<p class="mt-2 font-mono text-muted-foreground">
				{entry.vehicle.code}
			</p>
		</div>
		<div class="flex flex-wrap gap-1.5">
			<Badge variant="secondary">
				{entry.vehicle.license.toUpperCase()}
			</Badge>
			{#if showClass && entry.class}
				<Badge variant="outline">
					{entry.class}
				</Badge>
			{/if}
		</div>
		<ZincVehicleBadges vehicle={entry} showUnrestricted />
	</div>
</article>
