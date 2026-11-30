<script lang="ts">
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import { Button } from '#lib/components/ui/button/index.js';

	/**
	 * The way back to where a thing was found, as an icon at the start of its
	 * title row. Always the parent list, never the browser's history.
	 */
	let {
		href,
		label,
	}: {
		href: string;
		/** What it goes back to: "drivers" reads as "Back to drivers". */
		label: string;
	} = $props();
</script>

<Button
	{href}
	variant="ghost"
	size="icon-sm"
	aria-label="Back to {label}"
	title="Back to {label}"
	class="-ml-2 shrink-0 text-muted-foreground hover:text-foreground"
>
	<ChevronLeft class="size-5" aria-hidden="true" />
</Button>
