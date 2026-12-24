<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import type { ZincEventStatus } from '#lib/api.js';

	let { status }: { status: ZincEventStatus } = $props();
</script>

{#if status === 'live'}
	<Badge variant="outline" class="border-time-pb/40 bg-time-pb/15 text-time-pb">
		<span
			class="inline-block size-2 animate-pulse rounded-full bg-time-pb"
			aria-hidden="true"
		></span>
		Live
	</Badge>
{:else if status === 'upcoming'}
	<Badge
		variant="outline"
		class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
	>
		Upcoming
	</Badge>
{:else}
	<Badge variant="secondary">Finished</Badge>
{/if}
