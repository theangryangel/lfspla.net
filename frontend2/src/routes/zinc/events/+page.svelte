<script lang="ts">
	import DateTime from '#lib/components/app/DateTime.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import Thumbnail from '#lib/components/app/Thumbnail.svelte';
	import DriverCell from '#lib/components/app/zinc/DriverCell.svelte';
	import ZincEventStatusBadge from '#lib/components/app/zinc/ZincEventStatusBadge.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { ZincEventSummary } from '#lib/api.js';
	import { useNow } from '#lib/clock.svelte.js';
	import { countdown, distinctClasses, plural } from '#lib/zinc.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const now = useNow(() =>
		data.events.some(
			(e) =>
				e.status === 'live' ||
				(e.status === 'upcoming' && e.scheduled_at !== null),
		),
	);

	const liveEvents = $derived(data.events.filter((e) => e.status === 'live'));
	const upcomingEvents = $derived(
		data.events.filter((e) => e.status === 'upcoming'),
	);
	const finishedEvents = $derived(
		data.events.filter((e) => e.status === 'finished'),
	);

	function eventHref(event: ZincEventSummary): string {
		return `/zinc/events/${encodeURIComponent(event.id)}`;
	}
</script>

<svelte:head><title>Special events | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="flex w-full min-w-0 flex-1 flex-col">
	<ZincHeader title="Special events" />

	<PageIdentity label="Special events">
		<div class="max-w-2xl space-y-1 py-2">
			<h1 class="racing-page-title">Special events</h1>
			<p class="text-sm text-muted-foreground">
				One-off ZINC events with their own rules and standings, separate from
				regular rotating races and Safety Rating.
			</p>
		</div>
	</PageIdentity>

	<div class="mx-auto w-full max-w-screen-2xl space-y-8 p-4 md:p-6">
		{#if data.events.length === 0}
			<Empty title="No special events yet">
				<p>Check back soon for upcoming ZINC special events.</p>
			</Empty>
		{:else}
			{#snippet eventsTable(
				events: ZincEventSummary[],
				label: string,
				mode: 'live' | 'upcoming' | 'finished',
			)}
				<TableFrame appearance="data">
					<Table.Root aria-label={label}>
						<Table.Header>
							<Table.Row>
								<Table.Head class="w-2/5">Event</Table.Head>
								<Table.Head class="hidden sm:table-cell">Format</Table.Head>
								<Table.Head class="hidden md:table-cell">
									{#if mode === 'upcoming'}
										Starts
									{:else if mode === 'finished'}
										Winner
									{:else}
										Leader
									{/if}
								</Table.Head>
								<Table.Head class="text-right">
									{#if mode === 'live'}
										Time left
									{:else if mode === 'upcoming'}
										Countdown
									{:else}
										Summary
									{/if}
								</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each events as event (event.id)}
								<Table.Row>
									<Table.Cell class="max-w-0 py-3 whitespace-normal">
										<a
											href={eventHref(event)}
											class="group flex min-w-0 items-center gap-3"
										>
											{#if event.details.format === 'endurance'}
												<div
													class="hidden w-16 shrink-0 overflow-hidden rounded-xs border border-border sm:block"
												>
													<Thumbnail
														src={event.details.circuit.track.image?.url ??
															event.details.circuit.track.outline?.url}
													/>
												</div>
											{/if}
											<div class="min-w-0">
												<div class="flex flex-wrap items-center gap-2">
													<span
														class="truncate font-semibold text-foreground group-hover:underline"
													>
														{event.name}
													</span>
													<ZincEventStatusBadge status={event.status} />
												</div>
												{#if event.details.format === 'endurance'}
													<p class="truncate text-xs text-muted-foreground">
														{event.details.circuit.name}
														<span class="ml-1 font-mono">
															{event.details.circuit.track.code}
														</span>
														{#if event.details.circuit.layout}
															- <span class="font-mono text-foreground/80">
																{event.details.circuit.layout}
															</span>
														{/if}
													</p>
												{/if}
											</div>
										</a>
									</Table.Cell>

									<Table.Cell
										class="hidden py-3 whitespace-normal sm:table-cell"
									>
										{#if event.details.format === 'endurance'}
											{@const classes = distinctClasses(event.details.vehicles)}
											<div class="flex flex-wrap items-center gap-1.5">
												<Badge
													variant="outline"
													class="border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow"
												>
													{event.details.hours}h endurance
												</Badge>
												{#each classes as cls (cls)}
													<Badge variant="outline">{cls}</Badge>
												{/each}
												<span class="text-xs text-muted-foreground">
													{plural(event.details.vehicles.length, 'car')}
												</span>
											</div>
										{/if}
									</Table.Cell>

									<Table.Cell class="hidden max-w-0 py-3 md:table-cell">
										{#if mode === 'upcoming'}
											{#if event.scheduled_at}
												<DateTime value={event.scheduled_at} />
											{:else}
												<span class="text-muted-foreground">TBA</span>
											{/if}
										{:else if event.details.format === 'endurance' && event.details.leader}
											<DriverCell player={event.details.leader.player} />
											<span
												class="block truncate text-xs text-muted-foreground tabular-nums"
											>
												{plural(event.details.leader.laps_done, 'lap')}
											</span>
										{:else}
											<span class="text-muted-foreground">-</span>
										{/if}
									</Table.Cell>

									<Table.Cell class="py-3 text-right whitespace-nowrap">
										{#if event.details.format === 'endurance'}
											{#if mode === 'live'}
												{@const remaining = countdown(event.ends_at, now.ms)}
												<div class="flex flex-col items-end gap-0.5">
													<span
														class="font-mono font-semibold text-amber-700 tabular-nums dark:text-brand-yellow"
													>
														{remaining ?? 'Finishing'}
													</span>
													<span
														class="text-xs text-muted-foreground tabular-nums"
													>
														{plural(event.details.total_laps, 'lap')} - {plural(
															event.details.drivers,
															'driver',
														)}
													</span>
												</div>
											{:else if mode === 'upcoming'}
												{@const until = countdown(event.scheduled_at, now.ms)}
												{#if until}
													<span
														class="font-mono font-semibold text-amber-700 tabular-nums dark:text-brand-yellow"
													>
														in {until}
													</span>
												{:else}
													<span class="text-muted-foreground">-</span>
												{/if}
											{:else}
												<div class="flex flex-col items-end gap-0.5">
													<span class="tabular-nums">
														{plural(event.details.total_laps, 'lap')} - {plural(
															event.details.drivers,
															'driver',
														)}
													</span>
													{#if event.finished_at}
														<span class="text-xs text-muted-foreground">
															<DateTime value={event.finished_at} />
														</span>
													{/if}
												</div>
											{/if}
										{/if}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</TableFrame>
			{/snippet}

			{#if liveEvents.length > 0}
				<section aria-labelledby="live-events-heading" class="space-y-3">
					<h2 id="live-events-heading" class="racing-section-title">
						Live now
					</h2>
					{@render eventsTable(liveEvents, 'Live special events', 'live')}
				</section>
			{/if}

			{#if upcomingEvents.length > 0}
				<section aria-labelledby="upcoming-events-heading" class="space-y-3">
					<h2 id="upcoming-events-heading" class="racing-section-title">
						Upcoming
					</h2>
					{@render eventsTable(
						upcomingEvents,
						'Upcoming special events',
						'upcoming',
					)}
				</section>
			{/if}

			{#if finishedEvents.length > 0}
				<section aria-labelledby="past-events-heading" class="space-y-3">
					<h2 id="past-events-heading" class="racing-section-title">
						Past events
					</h2>
					{@render eventsTable(
						finishedEvents,
						'Past special events',
						'finished',
					)}
				</section>
			{/if}
		{/if}
	</div>
</main>
