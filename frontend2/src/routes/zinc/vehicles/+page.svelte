<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import ZincLicenceVehicles from '#lib/components/app/zinc/ZincLicenceVehicles.svelte';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
</script>

<svelte:head><title>Vehicles | ZINC | lfspla.net</title></svelte:head>
<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Vehicles" />
	<ZincSeriesBar />
	<div class="mx-auto w-full min-w-0 max-w-screen-2xl p-4 md:p-6">
		<ZincLicenceVehicles classes={data.classes} />
	</div>
</main>
