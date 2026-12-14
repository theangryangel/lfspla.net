<script lang="ts">
	import { page } from '$app/state';
	import Empty from '#lib/components/app/Empty.svelte';
	import type { LayoutProps } from './$types';
	let { data, children }: LayoutProps = $props();
	const base = $derived(
		`/hotlaps/${encodeURIComponent(data.era.id)}/rankings/${encodeURIComponent(page.params.rank ?? '')}`,
	);
	const info = $derived(page.route.id?.endsWith('/combinations') ?? false);
	const view = $derived(
		page.url.searchParams.get('view') === 'teams'
			? 'teams'
			: page.url.searchParams.get('view') === 'nations'
				? 'nations'
				: 'drivers',
	);
	const tabs = $derived([
		{ key: 'drivers', label: 'Personal', href: base },
		{ key: 'nations', label: 'Nations', href: `${base}?view=nations` },
		{ key: 'teams', label: 'Teams', href: `${base}?view=teams` },
	]);
</script>

{#if !data.ranking}
	<Empty title="No ranking in this era">
		<p>
			{data.era.title} does not offer the ranking “{page.params.rank}”. Choose
			another ranking or switch eras.
		</p>
	</Empty>
{:else}
	<div class="min-w-0 space-y-4">
		<div
			class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between"
		>
			<div class="space-y-1">
				<h2 class="racing-section-title">
					{info
						? 'Rank info & progress'
						: view === 'teams'
							? 'Team standings'
							: view === 'nations'
								? 'Nation standings'
								: 'Personal standings'}
				</h2>
				{#if !info}
					<p class="text-sm text-muted-foreground">
						{#if view === 'drivers'}
							Ranked by completed charts, then handicap.
						{:else}
							{view === 'teams' ? 'Active teams' : 'Nations'} ranked by points, then
							handicap.
						{/if}
					</p>
				{/if}
			</div>
			<nav
				aria-label="Ranking views"
				data-sveltekit-reset="false"
				class="flex flex-wrap items-center gap-2"
			>
				<div
					class="inline-flex w-fit items-center rounded-lg border border-input bg-background/60"
				>
					{#each tabs as tab, index (tab.key)}
						<a
							href={tab.href}
							aria-current={!info && view === tab.key ? 'page' : undefined}
							class={[
								'inline-flex h-8 items-center justify-center px-3 text-sm font-medium whitespace-nowrap transition-colors focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-ring',
								index > 0 && 'border-l border-input',
								index === 0 && 'rounded-l-lg',
								index === tabs.length - 1 && 'rounded-r-lg',
								!info && view === tab.key
									? 'bg-accent text-accent-foreground'
									: 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
							]}
						>
							{tab.label}
						</a>
					{/each}
				</div>
				<a
					href={`${base}/combinations${view === 'drivers' ? '' : `?view=${view}`}`}
					aria-current={info ? 'page' : undefined}
					class="inline-flex min-h-8 items-center justify-center rounded-lg border border-input px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring aria-[current=page]:bg-accent aria-[current=page]:text-accent-foreground"
				>
					Rank info &amp; progress
				</a>
			</nav>
		</div>
		{@render children()}
	</div>
{/if}
