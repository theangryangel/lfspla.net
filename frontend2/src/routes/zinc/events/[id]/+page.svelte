<script lang="ts">
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import EventMark from '#lib/components/app/zinc/EventMark.svelte';
	import EventResultsTable from '#lib/components/app/zinc/EventResultsTable.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import {
		eventKindLabel,
		eventStatusLabel,
		eventStatusDescription,
	} from '#lib/zinc-events.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const paragraphs = $derived(
		data.event.description
			.trim()
			.split(/\n\s*\n/)
			.filter(Boolean),
	);
</script>

<svelte:head>
	<title>{data.event.title} | Special events | ZINC | lfspla.net</title>
	<meta
		name="description"
		content={data.event.description.slice(0, 160) ||
			`${eventKindLabel(data.event.kind)} on the Zinc Live for Speed server.`}
	/>
</svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title={data.event.title} />

	<PageIdentity label="Event">
		<div class="flex min-w-0 items-center gap-3">
			<EventMark kind={data.event.kind} compact />
			<div class="flex min-w-0 flex-wrap items-baseline gap-x-2.5 gap-y-1">
				<h1 class="racing-page-title min-w-0 break-words">
					{data.event.title}
				</h1>
				<span class="font-mono text-sm text-muted-foreground">
					#{data.event.id}
				</span>
				<Badge
					variant="outline"
					class={data.event.status === 'active'
						? 'border-emerald-600/40 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400'
						: 'text-muted-foreground'}
				>
					{eventStatusLabel(data.event.status)}
				</Badge>
			</div>
		</div>
	</PageIdentity>

	<div class="mx-auto w-full max-w-screen-2xl p-4 md:p-6">
		<DataSplit secondaryLabelledBy="event-joining-heading">
			<div class="min-w-0 space-y-8">
				{#if data.results}
					<section aria-labelledby="event-results-heading" class="space-y-3">
						<div class="flex flex-wrap items-center gap-2">
							<h2 id="event-results-heading" class="racing-section-title">
								Results
							</h2>
							{#if data.results.pagination.total_items > 0}
								<Badge variant="outline" class="text-muted-foreground">
									{data.event.status === 'completed' ? 'Final' : 'Provisional'}
								</Badge>
							{/if}
						</div>
						{#if data.results.items.length}
							<EventResultsTable
								kind={data.event.kind}
								results={data.results.items}
							/>
						{:else if data.results.pagination.total_items > 0}
							<Empty title="No results on this page">
								<p>Choose an earlier page.</p>
							</Empty>
						{:else}
							<Empty
								title={data.event.status === 'completed'
									? 'No results recorded'
									: 'No results yet'}
							>
								<p>
									Driver standings will appear here as results are recorded.
								</p>
							</Empty>
						{/if}
						<PaginationControls
							pagination={data.results.pagination}
							label="drivers"
						/>
					</section>
				{/if}
				<section aria-labelledby="event-information" class="space-y-4">
					<h2 id="event-information" class="racing-section-title">
						Event information & rules
					</h2>
					{#if paragraphs.length}
						<div
							class="max-w-3xl space-y-4 text-sm leading-relaxed text-foreground/85"
						>
							{#each paragraphs as paragraph, index (index)}<p
									class="whitespace-pre-line break-words"
								>
									{paragraph}
								</p>{/each}
						</div>
					{:else}
						<p class="text-sm text-muted-foreground">
							Full event details will be announced here.
						</p>
					{/if}
				</section>
			</div>

			{#snippet secondary()}
				<section aria-labelledby="event-joining-heading" class="space-y-3">
					<h2 id="event-joining-heading" class="racing-section-title">
						Taking part
					</h2>
					<p class="text-sm leading-relaxed text-foreground/85">
						{eventStatusDescription(data.event.status)}
					</p>
					<dl class="space-y-3 text-sm">
						<div>
							<dt class="text-muted-foreground">Start</dt>
							<dd class="mt-0.5 font-medium">
								<DateTime value={data.event.scheduled_start_at} />
							</dd>
						</div>
						<div>
							<dt class="text-muted-foreground">Finish</dt>
							<dd class="mt-0.5 font-medium">
								{#if data.event.scheduled_end_at}<DateTime
										value={data.event.scheduled_end_at}
									/>{:else}<span aria-label="No finish time set">—</span>{/if}
							</dd>
						</div>
					</dl>
					<p class="text-xs text-muted-foreground">
						Times are shown in your local time.
					</p>
					{#if data.event.status === 'active' && data.join_url}
						<Button href={data.join_url} class="w-full">
							{data.event.kind === 'idle'
								? 'Join the lobby'
								: 'Join event'}<ExternalLinkIcon
								class="size-4"
								aria-hidden="true"
							/>
						</Button>
					{/if}
				</section>
			{/snippet}
		</DataSplit>
	</div>
</main>
