<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { handicapLabels } from '#lib/zinc.js';

	let {
		vehicle,
		compact = false,
		showUnrestricted = false,
	}: {
		vehicle: {
			h_mass: number;
			h_tres: number;
			tyres?: string[];
		};
		compact?: boolean;
		showUnrestricted?: boolean;
	} = $props();

	const labels = $derived(handicapLabels(vehicle));
</script>

{#if labels.length}
	{#if compact}
		{#each labels as label (label)}
			<span
				class="rounded-xs bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-800 dark:bg-amber-400/15 dark:text-amber-200"
			>
				{label}
			</span>
		{/each}
	{:else}
		<div class="flex flex-wrap gap-1.5">
			{#each labels as label (label)}
				<Badge
					variant="outline"
					class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
				>
					{label}
				</Badge>
			{/each}
		</div>
	{/if}
{:else if showUnrestricted}
	<p class="text-muted-foreground">Unrestricted setup</p>
{/if}
