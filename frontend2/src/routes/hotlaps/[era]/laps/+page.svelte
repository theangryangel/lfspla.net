<script lang="ts">
	import EraLapBrowser from '#lib/components/app/EraLapBrowser.svelte';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
</script>

<EraLapBrowser
	era={data.era}
	eras={data.eras}
	countries={data.countries}
	refreshKey={data}
/>
