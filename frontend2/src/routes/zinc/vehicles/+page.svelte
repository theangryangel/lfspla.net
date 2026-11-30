<script lang="ts">
	import CheckIcon from '@lucide/svelte/icons/check';
	import LockIcon from '@lucide/svelte/icons/lock';
	import Empty from '#lib/components/app/Empty.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import type { ZincVehicleClass } from '#lib/api.js';
	import {
		handicapLabels,
		safetyRating,
		zincVehicleAvailable,
	} from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let selectedClass = $state<string | null>(null);

	const visibleClasses = $derived(
		selectedClass
			? data.classes.filter((cls) => cls.name === selectedClass)
			: data.classes,
	);

	const myDriver = $derived(data.zincMyDriver);
	const myPoints = $derived(myDriver?.points ?? null);

	function classRangeLabel(cls: ZincVehicleClass): string {
		if (!cls.vehicles.length) return '';
		const points = cls.vehicles.map((v) => v.points_required);
		const min = Math.min(...points);
		const max = Math.max(...points);
		if (min === 0 && max === 0) return 'Starter';
		if (min === max) return `${min} ${min === 1 ? 'pt' : 'pts'}`;
		return `${min}-${max} pts`;
	}

	function classMinPoints(cls: ZincVehicleClass): number {
		if (!cls.vehicles.length) return 0;
		return Math.min(...cls.vehicles.map((v) => v.points_required));
	}
</script>

<svelte:head><title>Licences | Series | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Series - Licences" />
	<ZincSeriesBar />

	<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
		<div class="space-y-1">
			<h2 class="racing-section-title">Licence progression</h2>
			<p class="max-w-2xl text-sm text-muted-foreground">
				Earn ZINC points in official races to progress through vehicle classes
				and unlock faster machinery. Some vehicles also require a minimum Safety
				Rating to drive. Ballast and intake restrictions keep each class
				competitive.
			</p>
		</div>

		{#if data.classes.length > 1}
			<div class="flex flex-wrap items-center gap-2">
				<ToggleGroup.Root
					type="single"
					variant="outline"
					aria-label="Filter by vehicle class"
					value={selectedClass ?? '__all__'}
					onValueChange={(value) => {
						if (!value) return;
						selectedClass = value === '__all__' ? null : value;
					}}
					class="flex-wrap"
				>
					<ToggleGroup.Item value="__all__">All classes</ToggleGroup.Item>
					{#each data.classes as cls (cls.name)}
						<ToggleGroup.Item value={cls.name}>{cls.name}</ToggleGroup.Item>
					{/each}
				</ToggleGroup.Root>
			</div>
		{/if}

		{#if !visibleClasses.length}
			<Empty title="No vehicle classes configured yet">
				<p>The ZINC licence ladder has not been seeded yet.</p>
			</Empty>
		{:else}
			<div class="space-y-8">
				{#each visibleClasses as cls (cls.name)}
					{@const minPoints = classMinPoints(cls)}
					{@const classFullyUnlocked =
						myDriver != null &&
						cls.vehicles.every((v) => zincVehicleAvailable(v, myDriver))}
					{@const classLocked = myPoints != null && myPoints < minPoints}
					<section aria-labelledby="class-{cls.name}" class="space-y-3">
						<div class="flex flex-wrap items-center justify-between gap-2">
							<div>
								<div class="flex flex-wrap items-baseline gap-2">
									<h3
										id="class-{cls.name}"
										class="text-base font-semibold text-foreground"
									>
										{cls.name}
									</h3>
									<span class="font-mono text-xs text-muted-foreground">
										{classRangeLabel(cls)}
									</span>
								</div>
								{#if cls.description}
									<p class="text-xs text-muted-foreground">
										{cls.description}
									</p>
								{/if}
							</div>

							<div class="flex items-center gap-2">
								{#if classFullyUnlocked}
									<Badge
										variant="outline"
										class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
									>
										<CheckIcon class="size-3" aria-hidden="true" />
										Available
									</Badge>
								{:else if classLocked && myPoints != null}
									<Badge variant="outline" class="text-muted-foreground">
										<LockIcon class="size-3" aria-hidden="true" />
										{(minPoints - myPoints).toLocaleString()} pts to reach
									</Badge>
								{/if}
							</div>
						</div>

						<TableFrame appearance="data">
							<Table.Root aria-label="{cls.name} eligible vehicles">
								<Table.Header>
									<Table.Row>
										<Table.Head class="w-28 whitespace-nowrap">
											Unlock
										</Table.Head>
										<Table.Head class="w-1/2">Vehicle</Table.Head>
										<Table.Head class="hidden md:table-cell">
											Restrictions
										</Table.Head>
										<Table.Head class="text-right whitespace-nowrap">
											LFS
										</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each cls.vehicles as entry (entry.id)}
										{@const handicaps = handicapLabels(entry)}
										{@const unlocked =
											myDriver != null && zincVehicleAvailable(entry, myDriver)}
										{@const locked =
											myDriver != null &&
											!zincVehicleAvailable(entry, myDriver)}
										<Table.Row class={locked ? 'opacity-70' : undefined}>
											<Table.Cell class="whitespace-nowrap">
												<div class="flex flex-col gap-0.5">
													<span
														class={[
															'inline-flex items-center gap-1 font-mono text-xs font-semibold',
															unlocked
																? 'text-amber-700 dark:text-brand-yellow'
																: 'text-foreground/85',
														]}
													>
														{#if unlocked}
															<CheckIcon class="size-3" aria-hidden="true" />
														{:else if locked}
															<LockIcon
																class="size-3 text-muted-foreground"
																aria-hidden="true"
															/>
														{/if}
														{entry.points_required === 0
															? 'Starter'
															: `${entry.points_required} ${entry.points_required === 1 ? 'pt' : 'pts'}`}
													</span>
													{#if entry.min_safety_rating != null}
														<span
															class="font-mono text-[11px] text-sky-700 dark:text-sky-300"
														>
															SR {safetyRating(entry.min_safety_rating)}+
														</span>
													{/if}
												</div>
											</Table.Cell>

											<Table.Cell class="py-2.5 whitespace-normal">
												<div class="flex items-center gap-3 min-w-0">
													<div
														class="hidden w-12 shrink-0 overflow-hidden rounded-xs border border-border sm:block"
													>
														<Thumbnail src={entry.vehicle.image?.url} />
													</div>
													<div class="min-w-0">
														<div class="flex flex-wrap items-baseline gap-x-2">
															<span class="font-semibold text-foreground">
																{entry.name}
															</span>
															<span
																class="font-mono text-xs text-muted-foreground"
															>
																{entry.vehicle.code}
															</span>
														</div>
														{#if entry.name !== entry.vehicle.name}
															<p class="truncate text-xs text-muted-foreground">
																Based on {entry.vehicle.name}
															</p>
														{/if}
													</div>
												</div>
											</Table.Cell>

											<Table.Cell
												class="hidden whitespace-normal md:table-cell"
											>
												{#if handicaps.length}
													<div class="flex flex-wrap gap-1.5">
														{#each handicaps as label (label)}
															<Badge
																variant="outline"
																class="border-amber-500/40 bg-amber-500/10 text-[11px] text-amber-800 dark:border-amber-400/35 dark:bg-amber-400/10 dark:text-amber-200"
															>
																{label}
															</Badge>
														{/each}
													</div>
												{:else}
													<span class="text-xs text-muted-foreground">
														Unrestricted
													</span>
												{/if}
											</Table.Cell>

											<Table.Cell class="text-right whitespace-nowrap">
												<Badge variant="secondary" class="text-[11px]">
													{entry.vehicle.license}
												</Badge>
											</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</TableFrame>
					</section>
				{/each}
			</div>
		{/if}
	</div>
</main>
