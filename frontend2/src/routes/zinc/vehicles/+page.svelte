<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import ZincLicenceSummary from '#lib/components/app/zinc/ZincLicenceSummary.svelte';
	import ZincLicenceVehicles from '#lib/components/app/zinc/ZincLicenceVehicles.svelte';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
</script>

<svelte:head><title>Licences | ZINC | lfspla.net</title></svelte:head>
<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Licences" />
	<ZincSeriesBar />
	<div
		class="mx-auto grid w-full min-w-0 max-w-screen-2xl items-start gap-8 p-4 md:p-6"
		class:lg:grid-cols-[minmax(0,1fr)_18rem]={data.zincMyDriver != null}
	>
		{#if data.zincMyDriver}
			<aside aria-label="Your ZINC licence" class="min-w-0 lg:order-2">
				<ZincLicenceSummary
					classes={data.classes}
					driver={data.zincMyDriver}
					showPoints
				/>
			</aside>
		{/if}
		<div class="min-w-0 space-y-6 lg:order-1">
			<div class="max-w-prose space-y-1">
				<h2 class="racing-section-title">Licence progression</h2>
				<p class="text-sm text-muted-foreground">
					Earn ZINC points in official races to unlock faster machinery. Some
					vehicles also require a minimum safety rating. Ballast, intake
					restrictions and tyre choices define each variant.
				</p>
			</div>
			<ZincLicenceVehicles classes={data.classes} driver={data.zincMyDriver} />
		</div>
	</div>
</main>
