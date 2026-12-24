<script lang="ts">
	import type { ZincVehicleClass } from '#lib/api.js';
	import ChoiceSelect from '#lib/components/app/ChoiceSelect.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import ZincVehicleCard from '#lib/components/app/zinc/ZincVehicleCard.svelte';

	let { classes }: { classes: ZincVehicleClass[] } = $props();
	let selectedClass = $state('');
	const activeClass = $derived(
		selectedClass && classes.some((cls) => cls.name === selectedClass)
			? selectedClass
			: '',
	);
	const classOptions = $derived([
		{ value: '', label: 'All classes' },
		...classes.map((cls) => ({
			value: cls.name,
			label: `${cls.name} (${cls.vehicles.length})`,
		})),
	]);
	const id = $props.id();
	const visibleClasses = $derived(
		classes.filter(
			(cls) =>
				(!activeClass || cls.name === activeClass) && cls.vehicles.length > 0,
		),
	);
</script>

<section aria-labelledby={`${id}-title`} class="@container space-y-4">
	<div class="space-y-1">
		<h2 id={`${id}-title`} class="racing-section-title">Vehicles</h2>
		<p class="text-sm text-muted-foreground">
			Every vehicle class and variant configured in ZINC. Ballast, intake
			restrictions and tyre choices keep grids closely matched.
		</p>
	</div>
	<div class="flex flex-wrap items-end gap-3">
		<div class="min-w-0 space-y-1 text-sm">
			<span class="block text-muted-foreground">Class</span>
			<ChoiceSelect
				label="Class"
				value={activeClass}
				options={classOptions}
				class="w-full min-w-56 sm:w-64"
				onValueChange={(value) => (selectedClass = value)}
			/>
		</div>
	</div>
	{#if !visibleClasses.length}
		<Empty title="No vehicles configured yet">
			<p>No ZINC vehicles have been configured yet.</p>
		</Empty>
	{:else}
		{#each visibleClasses as cls (cls.name)}
			<section aria-label="{cls.name} vehicles" class="space-y-3">
				<div class="space-y-1">
					<h3 class="flex flex-wrap items-baseline gap-x-3 font-semibold">
						{cls.name}
					</h3>
					{#if cls.description}<p class="text-sm text-muted-foreground">
							{cls.description}
						</p>{/if}
				</div>
				<div
					class="grid grid-cols-1 gap-3 @min-[560px]:grid-cols-3 @min-[1024px]:grid-cols-6"
				>
					{#each cls.vehicles as entry (entry.id)}
						<ZincVehicleCard {entry} />
					{/each}
				</div>
			</section>
		{/each}
	{/if}
</section>
