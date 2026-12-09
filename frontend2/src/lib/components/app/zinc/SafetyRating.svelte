<script lang="ts">
	import { safetyRating, safetyRatingClass } from '#lib/zinc.js';
	let { value }: { value: number } = $props();
</script>

<span class={['font-mono tabular-nums', safetyRatingClass(value)]}>
	{safetyRating(value)}
</span>
