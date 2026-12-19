<script lang="ts">
	import { page } from '$app/state';
	import EraLapBrowser from '#lib/components/app/EraLapBrowser.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import Flag from '#lib/components/app/Flag.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
	const base = $derived(`/hotlaps/${encodeURIComponent(data.era.id)}`);
	const opensInFuture = $derived(
		!data.era.open &&
			!!data.era.opens_at &&
			new Date(data.era.opens_at).getTime() > Date.now(),
	);
	const views = [
		{ key: 'drivers', label: 'Personal' },
		{ key: 'nations', label: 'Nations' },
		{ key: 'teams', label: 'Teams' },
	];
	function holderHref(key: string) {
		const query = new URLSearchParams(page.url.searchParams.toString());
		if (key === 'drivers') query.delete('holders');
		else query.set('holders', key);
		query.delete('holders_page');
		return `${base}${query.size ? `?${query}` : ''}`;
	}
</script>

<div class="min-w-0 space-y-8">
	<header class="space-y-3">
		<h1 class="sr-only">{data.era.title} Hotlaps</h1>
		<p class="text-sm text-muted-foreground">
			{#if data.era.open}Replays recorded with LFS {data.era.version_requirement}.
			{:else}Records from LFS {data.era.version_requirement}. Closed for uploads.{/if}
			{#if data.era.opens_at}
				{opensInFuture ? 'Opens' : 'Opened'}
				<DateTime value={data.era.opens_at} format="date" />.
			{/if}
			{#if data.era.closes_at}
				{data.era.open || opensInFuture ? 'Closes' : 'Closed'}
				<DateTime value={data.era.closes_at} format="date" />.
			{/if}
		</p>
	</header>
	{#if data.era.description}
		<aside
			aria-label="Era notes"
			class="border-l-2 border-primary/40 bg-muted/30 px-4 py-3 text-sm leading-relaxed text-muted-foreground"
		>
			<p class="max-w-prose">{data.era.description}</p>
		</aside>
	{/if}
	<DataSplit
		class="xl:grid-cols-[minmax(0,5fr)_minmax(0,3fr)]"
		secondaryLabelledBy="record-holders-title"
	>
		<section class="min-w-0 space-y-3" aria-labelledby="recent-laps-title">
			<div class="flex min-h-8 items-center justify-between gap-3">
				<h2 id="recent-laps-title" class="racing-section-title">Laps</h2>
			</div>
			<p class="text-sm text-muted-foreground">Browse laps across this era.</p>
			<EraLapBrowser
				era={data.era}
				eras={data.eras}
				countries={data.countries}
				refreshKey={data.eraStats}
			/>
		</section>
		{#snippet secondary()}
			<section class="min-w-0 space-y-3">
				<div class="flex flex-col items-start gap-3">
					<div class="min-w-0 space-y-1">
						<h2 id="record-holders-title" class="racing-section-title">
							World record holders
						</h2>
						<p class="text-sm text-muted-foreground">
							Current world records across all charts in this era.
						</p>
					</div>
					<nav
						aria-label="World record holder views"
						data-sveltekit-reset="false"
						class="inline-flex w-fit items-center rounded-lg border border-input bg-background/60"
					>
						{#each views as view, index (view.key)}
							<a
								href={holderHref(view.key)}
								aria-current={data.holderView === view.key ? 'page' : undefined}
								class={[
									'inline-flex h-8 items-center justify-center px-3 text-sm font-medium transition-colors focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-ring',
									index > 0 && 'border-l border-input',
									index === 0 && 'rounded-l-lg',
									index === 2 && 'rounded-r-lg',
									data.holderView === view.key
										? 'bg-accent text-accent-foreground'
										: 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
								]}
							>
								{view.label}
							</a>
						{/each}
					</nav>
				</div>
				{#if data.holders.length}
					<TableFrame appearance="data">
						<Table.Root>
							<Table.Header>
								<Table.Row>
									<Table.Head>#</Table.Head><Table.Head>
										{data.holderView === 'teams'
											? 'Team'
											: data.holderView === 'nations'
												? 'Nation'
												: 'Driver'}
									</Table.Head><Table.Head class="text-right">
										World records
									</Table.Head>
								</Table.Row>
							</Table.Header>
							<Table.Body>
								{#each data.holders as holder (holder.href)}
									<Table.Row>
										<Table.Cell class="tabular-nums">
											{holder.position}
										</Table.Cell>
										<Table.Cell class="whitespace-normal">
											<div class="flex items-center gap-1">
												{#if holder.flag || holder.country}<Flag
														code={holder.flag}
														fallback={holder.country}
													/>{/if}<a
													class="font-medium hover:underline"
													href={holder.href}
												>
													{#if holder.tag}<span
															class="mr-1 text-muted-foreground"
														>
															{holder.tag}
														</span>{/if}{holder.name}
												</a>
											</div>
										</Table.Cell>
										<Table.Cell class="text-right font-semibold tabular-nums">
											{holder.world_records.toLocaleString()}
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					</TableFrame>
				{:else}<Empty
						title={data.holderPagination.total_items > 0
							? 'No holders on this page'
							: 'No world records yet'}
					/>{/if}
				{#if data.holderView === 'teams'}<p
						class="text-sm text-muted-foreground"
					>
						Records held by current members of active teams. Drivers contribute
						to each team they belong to.
					</p>{/if}
				<PaginationControls
					pagination={data.holderPagination}
					pageKey="holders_page"
					label="holders"
				/>
			</section>
		{/snippet}
	</DataSplit>
</div>
