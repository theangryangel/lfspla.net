<script lang="ts">
	import CircleHelp from '@lucide/svelte/icons/circle-help';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useHelp, type HelpTopic } from '#lib/help.svelte.js';

	/**
	 * Opens the help for the page you're on, from the site navigation. The
	 * root layout shows it only when the page has a help topic.
	 */
	let { topic }: { topic: HelpTopic } = $props();
	const help = useHelp();
	const label = $derived(`Help with ${topic}`);
</script>

<Button
	data-help-trigger
	variant="outline"
	size="icon"
	aria-label={label}
	title={label}
	aria-expanded={help.open}
	aria-controls="page-help"
	onclick={(event) => help.toggle(event.currentTarget)}
>
	<CircleHelp class="size-4" aria-hidden="true" />
</Button>
