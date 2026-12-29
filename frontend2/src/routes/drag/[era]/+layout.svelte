<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import CheckIcon from '@lucide/svelte/icons/check';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { dragTime } from '#lib/drag.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps & { children: Snippet } = $props();

	const base = $derived(`/drag/${encodeURIComponent(data.era.id)}`);
	const dragEras = $derived(data.eras.filter((era) => era.has_drag));
	const eraGroups = $derived([
		{
			label: 'Open eras',
			eras: [...dragEras].reverse().filter((era) => era.open),
		},
		{
			label: 'Historical eras',
			eras: [...dragEras].reverse().filter((era) => !era.open),
		},
	]);

	const trackSuffix = $derived(
		data.dragTracks.length > 1
			? `?track=${encodeURIComponent(data.activeTrack.code)}`
			: '',
	);

	function eraHref(id: string) {
		return `/drag/${encodeURIComponent(id)}`;
	}

	function stripHref(trackCode: string) {
		const url = new URL(page.url.href);
		url.searchParams.delete('page');
		if (page.params.track && page.params.vehicle) {
			url.searchParams.delete('track');
			return `${base}/${encodeURIComponent(trackCode)}/${encodeURIComponent(page.params.vehicle)}${url.search}`;
		}
		url.searchParams.set('track', trackCode);
		return url.pathname + url.search;
	}

	const navigation = $derived([
		{
			label: 'Leaderboard',
			href: `${base}${trackSuffix}`,
			current: page.url.pathname === base,
		},
		{ label: 'My submissions', href: `${base}/submissions` },
	]);

	const highlights = $derived([
		{
			label: 'Quickest ET',
			value: data.stripStats.quickestOverall
				? dragTime(data.stripStats.quickestOverall.lap_time_ms)
				: '-',
			variant: 'purple' as const,
		},
		{
			label: 'Drivers',
			value:
				data.stripStats.drivers == null
					? '-'
					: data.stripStats.drivers.toLocaleString(),
			variant: 'cyan' as const,
		},
		{
			label: 'Passes',
			value:
				data.stripStats.passes == null
					? '-'
					: data.stripStats.passes.toLocaleString(),
			variant: 'yellow' as const,
		},
	]);
</script>

{#snippet stripMark()}
	<div class="flex flex-wrap items-center gap-x-2 gap-y-1">
		<DropdownMenu.Root>
			<DropdownMenu.Trigger
				aria-label={`${data.era.title} Drag: choose an era`}
				class="racing-section-title flex max-w-full items-center gap-2 text-left hover:text-muted-foreground focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-ring"
			>
				<span class="min-w-0 break-words">{data.era.title} Drag</span>
				<ChevronDownIcon class="size-4 shrink-0" aria-hidden="true" />
			</DropdownMenu.Trigger>
			<DropdownMenu.Content
				align="start"
				class="max-h-[min(24rem,var(--bits-dropdown-menu-content-available-height))] max-w-[calc(100vw-2rem)]"
			>
				{#each eraGroups as group (group.label)}
					{#if group.eras.length}
						<DropdownMenu.Group>
							<DropdownMenu.GroupHeading>
								{group.label}
							</DropdownMenu.GroupHeading>
							{#each group.eras as era (era.id)}
								<DropdownMenu.Item>
									{#snippet child({ props })}
										<a
											{...props}
											href={eraHref(era.id)}
											aria-current={era.id === data.era.id ? 'true' : undefined}
										>
											<span class="min-w-0 flex-1 break-words">
												{era.title}
											</span>
											{#if era.id === data.era.id}<CheckIcon
													class="size-4 shrink-0"
													aria-hidden="true"
												/>{/if}
										</a>
									{/snippet}
								</DropdownMenu.Item>
							{/each}
						</DropdownMenu.Group>
					{/if}
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Root>

		<span class="text-muted-foreground/50 select-none" aria-hidden="true">
			/
		</span>

		{#if data.dragTracks.length > 1}
			<DropdownMenu.Root>
				<DropdownMenu.Trigger
					aria-label={`${data.activeTrack.name} (${data.activeTrack.code}): choose a drag strip`}
					class="racing-section-title flex max-w-full items-center gap-1.5 text-left text-muted-foreground hover:text-foreground focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-ring"
				>
					<span class="min-w-0 break-words">
						{data.activeTrack.name} ({data.activeTrack.code})
					</span>
					<ChevronDownIcon class="size-4 shrink-0" aria-hidden="true" />
				</DropdownMenu.Trigger>
				<DropdownMenu.Content
					align="start"
					class="max-h-[min(24rem,var(--bits-dropdown-menu-content-available-height))] max-w-[calc(100vw-2rem)]"
				>
					{#each data.dragTracks as track (track.code)}
						<DropdownMenu.Item>
							{#snippet child({ props })}
								<a
									{...props}
									href={stripHref(track.code)}
									aria-current={track.code === data.activeTrack.code
										? 'true'
										: undefined}
								>
									<span class="min-w-0 flex-1 break-words">{track.name}</span>
									<span class="font-mono text-xs text-muted-foreground">
										{track.code}
									</span>
									{#if track.code === data.activeTrack.code}<CheckIcon
											class="size-4 shrink-0"
											aria-hidden="true"
										/>{/if}
								</a>
							{/snippet}
						</DropdownMenu.Item>
					{/each}
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		{:else}
			<span class="racing-section-title text-muted-foreground">
				{data.activeTrack.name} ({data.activeTrack.code})
			</span>
		{/if}
	</div>
{/snippet}

{#snippet highlightBar(tiles: boolean)}
	<div
		class="drag-highlights min-w-0 items-stretch {tiles
			? 'grid grid-cols-3'
			: 'hidden self-stretch xl:flex'}"
		data-tiles={tiles || undefined}
	>
		{#each highlights as stat, index (stat.label)}
			<RecordHighlight
				title={stat.label}
				variant={stat.variant}
				showTitle={false}
				compact
				flushEnd={index === highlights.length - 1}
				class={tiles
					? 'content-center px-3 py-2 lg:w-auto'
					: 'content-center px-3 py-2 lg:w-auto lg:px-7 lg:py-0'}
			>
				<p
					class="flex items-baseline gap-x-1.5 {tiles
						? 'flex-wrap justify-center'
						: 'whitespace-nowrap'}"
				>
					<span class="drag-figure tabular-nums">{stat.value}</span>
					<span class="racing-tab">{stat.label}</span>
				</p>
			</RecordHighlight>
		{/each}
	</div>
{/snippet}

{#snippet stripActions()}
	{#if data.era.open}
		<a
			href={`${base}/submissions`}
			class="racing-tab inline-flex items-center gap-1.5 border-b-2 border-transparent py-3 whitespace-nowrap text-foreground transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
		>
			<UploadIcon class="size-4" aria-hidden="true" />
			Upload replays
		</a>
	{/if}
	{@render highlightBar(false)}
{/snippet}

<main id="main" class="w-full min-w-0 flex-1">
	<SectionBar
		label="Drag Strip"
		compact
		items={navigation}
		mark={stripMark}
		actions={stripActions}
	/>
	<div class="border-b xl:hidden">
		{@render highlightBar(true)}
	</div>
	{@render children()}
</main>

<style>
	.drag-highlights {
		--header-bleed: calc(
			max(0px, (100cqw - 96rem) / 2) + var(--section-bar-gutter, 1rem)
		);
	}
	.drag-highlights:not([data-tiles])
		:global(.record-highlight:last-child)::before {
		right: calc(-1 * var(--header-bleed));
	}
	.drag-highlights[data-tiles] :global(.record-highlight)::before {
		clip-path: none;
	}
	@media (min-width: 64rem) {
		.drag-highlights:not([data-tiles])
			:global(.record-highlight + .record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
	.drag-figure {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: 1.5rem;
		font-weight: 700;
		font-style: italic;
		line-height: 1;
	}
</style>
