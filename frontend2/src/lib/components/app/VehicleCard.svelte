<script lang="ts">
	import type { VehicleSummary } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { CARD } from '#lib/picker.js';
	import Thumbnail from './Thumbnail.svelte';

	let {
		vehicle,
		onSelect,
		selected = false,
	}: {
		vehicle: VehicleSummary;
		onSelect: (vehicle: VehicleSummary) => void;
		selected?: boolean;
	} = $props();
</script>

<button
	type="button"
	class={CARD}
	aria-current={selected ? 'true' : undefined}
	onclick={() => onSelect(vehicle)}
>
	<Thumbnail src={vehicle.image?.url} />
	<div class="flex items-center gap-1.5 p-2">
		<div class="min-w-0 flex-1">
			<span class="block truncate text-sm font-medium">{vehicle.name}</span>
			<div class="font-mono text-sm text-muted-foreground">{vehicle.code}</div>
		</div>
		<Badge variant="secondary">{vehicle.license}</Badge>
	</div>
</button>
