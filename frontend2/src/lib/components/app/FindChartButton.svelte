<script lang="ts">
	import SearchIcon from '@lucide/svelte/icons/search';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useChartFinder } from '#lib/picker.js';
	const finder = useChartFinder();
</script>

<Button
	variant="outline"
	aria-haspopup="dialog"
	onclick={(event) => finder.open({ from: event.currentTarget })}
>
	<SearchIcon class="size-4" aria-hidden="true" />Find your next hotlap
</Button>
