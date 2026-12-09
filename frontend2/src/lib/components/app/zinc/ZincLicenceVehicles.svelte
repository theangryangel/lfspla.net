<script lang="ts">
	import type { ZincVehicleClass } from '#lib/api.js';
	import {
		handicapLabels,
		safetyRating,
		zincVehicleAvailable,
	} from '#lib/zinc.js';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';

	let {
		classes,
		driver = null,
		availableOnly = false,
	}: {
		classes: ZincVehicleClass[];
		driver?: { points: number; safetyRating: number } | null;
		availableOnly?: boolean;
	} = $props();
	let selectedClass = $state<string | null>(null);
	const activeClass = $derived(
		selectedClass &&
			(selectedClass === '__all__' ||
				classes.some((cls) => cls.name === selectedClass))
			? selectedClass
			: !availableOnly
				? '__all__'
				: (classes.find((cls) =>
						cls.vehicles.some(
							(vehicle) =>
								driver != null && zincVehicleAvailable(vehicle, driver),
						),
					)?.name ??
					classes[0]?.name ??
					'__all__'),
	);
	let access = $state<string | null>(null);
	const currentAccess = $derived(
		driver ? (access ?? (availableOnly ? 'available' : 'all')) : 'all',
	);
	const id = $props.id();
	const visibleClasses = $derived(
		classes
			.filter((cls) => activeClass === '__all__' || cls.name === activeClass)
			.map((cls) => ({
				...cls,
				available: cls.vehicles.filter(
					(vehicle) => driver != null && zincVehicleAvailable(vehicle, driver),
				).length,
				vehicles: cls.vehicles.filter(
					(vehicle) =>
						currentAccess === 'all' ||
						(driver != null && zincVehicleAvailable(vehicle, driver)),
				),
			}))
			.filter((cls) => cls.vehicles.length),
	);
</script>

<section aria-labelledby={`${id}-title`} class="@container space-y-4">
	<div class="space-y-1">
		<h2 id={`${id}-title`} class="racing-section-title">Vehicles</h2>
		<p class="text-sm text-muted-foreground">
			{driver
				? "Availability reflects this driver's points and safety rating."
				: 'Earn points and meet safety requirements to unlock vehicle variants.'}
			Individual venues may add requirements.
		</p>
	</div>
	<div class="flex flex-wrap items-end gap-3">
		<label class="min-w-0 flex-1 space-y-1 text-sm">
			<span class="block text-muted-foreground">Class</span>
			<select
				value={activeClass}
				onchange={(event) => (selectedClass = event.currentTarget.value)}
				class="w-full min-w-0 rounded-sm border bg-background px-3 py-2 text-foreground"
			>
				<option value="__all__">All classes</option>
				{#each classes as cls (cls.name)}
					<option value={cls.name}>
						{cls.name}{#if driver}
							({cls.vehicles.filter((vehicle) =>
								zincVehicleAvailable(vehicle, driver),
							).length}/{cls.vehicles.length} available){/if}
					</option>
				{/each}
			</select>
		</label>
		{#if driver}<label class="min-w-0 space-y-1 text-sm">
				<span class="block text-muted-foreground">Show</span>
				<select
					value={currentAccess}
					onchange={(event) => (access = event.currentTarget.value)}
					class="max-w-full rounded-sm border bg-background px-3 py-2 text-foreground"
				>
					<option value="available">Available vehicles</option>
					<option value="all">All vehicles</option>
				</select>
			</label>{/if}
	</div>
	{#if !visibleClasses.length}
		<Empty
			title={classes.length
				? 'No available vehicles in this selection'
				: 'No vehicles configured yet'}
		>
			<p>
				{classes.length
					? 'Choose another class or show all vehicles to see the unlock requirements.'
					: 'The ZINC licence ladder has not been configured yet.'}
			</p>
		</Empty>
	{:else}
		{#each visibleClasses as cls (cls.name)}
			<section aria-label="{cls.name} vehicles" class="space-y-3">
				<div class="space-y-1">
					<h3 class="flex flex-wrap items-baseline gap-x-3 font-semibold">
						{cls.name}
						{#if driver}<span class="text-sm font-normal text-muted-foreground">
								{cls.available} available
							</span>{/if}
					</h3>
					{#if cls.description}<p class="text-sm text-muted-foreground">
							{cls.description}
						</p>{/if}
				</div>
				<div
					class="grid grid-cols-1 gap-3 @min-[560px]:grid-cols-3 @min-[1024px]:grid-cols-6"
				>
					{#each cls.vehicles as entry (entry.id)}
						{@const available =
							driver != null && zincVehicleAvailable(entry, driver)}
						{@const handicaps = handicapLabels(entry)}

						<article
							class="flex h-full min-w-0 flex-col overflow-hidden rounded-sm border bg-card text-card-foreground"
						>
							<Thumbnail src={entry.vehicle.image?.url} />
							<div class="flex flex-1 flex-col gap-3 p-3 text-sm">
								<div>
									<h4 class="break-words text-sm font-medium">{entry.name}</h4>
									<p class="mt-2 font-mono text-muted-foreground">
										{entry.vehicle.code}
									</p>
									{#if entry.name !== entry.vehicle.name}
										<p class="mt-1 break-words text-muted-foreground">
											{entry.vehicle.name}
										</p>
									{/if}
								</div>
								<div class="flex flex-wrap gap-1.5">
									<Badge variant="secondary">
										{entry.vehicle.license.toUpperCase()}
									</Badge>
									{#if driver}
										<Badge variant={available ? 'secondary' : 'outline'}>
											{available ? 'Available' : 'Locked'}
										</Badge>
									{/if}
								</div>
								{#if handicaps.length}
									<div class="flex flex-wrap gap-1.5">
										{#each handicaps as label (label)}
											<Badge
												variant="outline"
												class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
											>
												{label}
											</Badge>
										{/each}
									</div>
								{:else}
									<p class="text-muted-foreground">Unrestricted setup</p>
								{/if}
								<div class="flex flex-wrap gap-x-3 gap-y-1">
									<span class="text-foreground">
										{entry.points_required === 0
											? 'Starter'
											: `${entry.points_required.toLocaleString()} points`}
									</span>
									{#if entry.min_safety_rating != null}
										<span class="text-muted-foreground">
											SR {safetyRating(entry.min_safety_rating)}+
										</span>
									{/if}
								</div>
								{#if driver && !available}
									<p>
										{#if entry.points_required > driver.points}{(
												entry.points_required - driver.points
											).toLocaleString()} more points required.{/if}
										{#if (entry.min_safety_rating ?? 0) > driver.safetyRating}Requires
											SR {safetyRating(entry.min_safety_rating!)}.{/if}
									</p>
								{/if}
							</div>
						</article>
					{/each}
				</div>
			</section>
		{/each}
	{/if}
</section>
