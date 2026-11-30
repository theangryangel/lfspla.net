<script lang="ts">
	import type { ZincVehicleClass } from '#lib/api.js';
	import FactList from '#lib/components/app/FactList.svelte';
	import SafetyRating from './SafetyRating.svelte';
	import { zincVehicleAvailable } from '#lib/zinc.js';
	let {
		classes,
		driver,
		showPoints = false,
		linkToLadder = false,
	}: {
		classes: ZincVehicleClass[];
		driver: { points: number; safetyRating: number };
		showPoints?: boolean;
		linkToLadder?: boolean;
	} = $props();
	const id = $props.id();
	const vehicles = $derived(classes.flatMap((cls) => cls.vehicles));
	const available = $derived(
		vehicles.filter((vehicle) => zincVehicleAvailable(vehicle, driver)),
	);
	const earned = $derived(
		vehicles.filter((vehicle) => vehicle.points_required <= driver.points),
	);
	const nextPoints = $derived(
		vehicles
			.filter((vehicle) => vehicle.points_required > driver.points)
			.reduce<number | null>(
				(next, vehicle) =>
					next === null
						? vehicle.points_required
						: Math.min(next, vehicle.points_required),
				null,
			),
	);
	const nextVehicles = $derived(
		vehicles.filter((vehicle) => vehicle.points_required === nextPoints),
	);
</script>

{#snippet ratingValue()}<SafetyRating value={driver.safetyRating} />{/snippet}
<section aria-labelledby={`${id}-title`} class="space-y-3">
	<h2 id={`${id}-title`} class="racing-section-title">Licence</h2>
	<FactList
		label="ZINC licence"
		facts={[
			...(showPoints
				? [{ label: 'Licence points', value: driver.points.toLocaleString() }]
				: []),
			{ label: 'Safety rating', value: ratingValue },
			{
				label: 'Variants earned',
				value: `${earned.length} / ${vehicles.length}`,
			},
			{
				label: 'Available to drive',
				value: available.length.toLocaleString(),
			},
		]}
	/>
	{#if earned.length > available.length}
		<p class="text-sm text-muted-foreground">
			{earned.length - available.length} earned variants need a higher safety rating.
		</p>
	{/if}
	{#if nextPoints !== null}
		<div class="space-y-2 border-l-2 border-brand-yellow pl-3">
			<h3 class="text-sm font-semibold">Next unlock</h3>
			<p class="text-sm text-muted-foreground">
				{(nextPoints - driver.points).toLocaleString()} points to go
			</p>
			<ul class="space-y-1 text-sm text-muted-foreground">
				{#each nextVehicles as vehicle (vehicle.id)}<li>
						{vehicle.name}
					</li>{/each}
			</ul>
		</div>
	{:else if vehicles.length}
		<p class="text-sm font-medium">All points unlocks earned.</p>
	{/if}
	{#if linkToLadder}<a
			href="/zinc/vehicles"
			class="inline-block text-sm text-primary hover:underline"
		>
			Licence ladder and requirements
		</a>{/if}
</section>
