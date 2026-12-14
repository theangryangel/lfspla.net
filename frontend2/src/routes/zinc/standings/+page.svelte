<script lang="ts">
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import StandingsTable from '#lib/components/app/zinc/StandingsTable.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import SafetyRating from '#lib/components/app/zinc/SafetyRating.svelte';
	import type { StandingsView } from './+page';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const tabs: { key: StandingsView; label: string; href: string }[] = [
		{ key: 'drivers', label: 'Personal', href: '/zinc/standings' },
		{ key: 'nations', label: 'Nations', href: '/zinc/standings?view=nations' },
		{ key: 'teams', label: 'Teams', href: '/zinc/standings?view=teams' },
	];

	const pageTitle = $derived(
		data.view === 'nations'
			? 'Nation standings | ZINC | lfspla.net'
			: data.view === 'teams'
				? 'Team standings | ZINC | lfspla.net'
				: 'Standings | ZINC | lfspla.net',
	);
</script>

<svelte:head><title>{pageTitle}</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Standings" />
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<div
			class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between"
		>
			<div class="space-y-1">
				<h2 class="racing-section-title">
					{#if data.view === 'nations'}
						Nation standings
					{:else if data.view === 'teams'}
						Team standings
					{:else}
						Personal standings
					{/if}
				</h2>
				<p class="text-sm text-muted-foreground">
					{#if data.view === 'nations'}
						Combined ZINC points, wins, and podiums by driver nationality.
					{:else if data.view === 'teams'}
						Combined ZINC points, wins, and podiums across active teams.
					{:else}
						Ranked by points, then wins.
					{/if}
				</p>
			</div>

			<nav
				aria-label="Standings view"
				data-sveltekit-reset="false"
				class="inline-flex w-fit items-center rounded-lg border border-input bg-background/60"
			>
				{#each tabs as tab, index (tab.key)}
					<a
						href={tab.href}
						aria-current={data.view === tab.key ? 'page' : undefined}
						class={[
							'inline-flex h-8 items-center justify-center px-3 text-sm font-medium whitespace-nowrap transition-colors focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-ring',
							index > 0 && 'border-l border-input',
							index === 0 && 'rounded-l-lg',
							index === tabs.length - 1 && 'rounded-r-lg',
							data.view === tab.key
								? 'bg-accent text-accent-foreground'
								: 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
						]}
					>
						{tab.label}
					</a>
				{/each}
			</nav>
		</div>

		{#if data.view === 'nations' && data.nations}
			{#if data.nations.items.length}
				<TableFrame appearance="data">
					<Table.Root aria-label="Nation standings">
						<Table.Header>
							<Table.Row>
								<Table.Head class="w-14">#</Table.Head>
								<Table.Head class="w-full">Nation</Table.Head>
								<Table.Head class="hidden text-right sm:table-cell">
									Drivers
								</Table.Head>
								<Table.Head class="text-right">Points</Table.Head>
								<Table.Head
									class="hidden text-right md:table-cell"
									title="Average Safety Rating"
								>
									Avg SR
								</Table.Head>
								<Table.Head class="text-right">Wins</Table.Head>
								<Table.Head class="hidden text-right sm:table-cell">
									Podiums
								</Table.Head>
								<Table.Head class="hidden text-right md:table-cell">
									Races
								</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each data.nations.items as row (row.country.code)}
								<Table.Row>
									<Table.Cell class="tabular-nums text-muted-foreground">
										{row.position}
									</Table.Cell>
									<Table.Cell class="max-w-0">
										<div class="flex min-w-0 items-center gap-2.5">
											<Flag code={row.country.code} class="shrink-0" />
											<span class="truncate font-semibold text-foreground">
												{row.country.name}
											</span>
											<span class="font-mono text-xs text-muted-foreground">
												{row.country.code}
											</span>
										</div>
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums text-muted-foreground sm:table-cell"
									>
										{row.drivers.toLocaleString()}
									</Table.Cell>
									<Table.Cell class="text-right font-semibold tabular-nums">
										{row.points.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class={[
											'hidden text-right font-mono font-semibold tabular-nums md:table-cell',
										]}
									>
										<SafetyRating value={row.avg_safety_rating} />
									</Table.Cell>
									<Table.Cell class="text-right tabular-nums">
										{row.wins.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums sm:table-cell"
									>
										{row.podiums.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums text-muted-foreground md:table-cell"
									>
										{row.races.toLocaleString()}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</TableFrame>
			{:else if data.nations.pagination.total_items > 0}
				<Empty title="No nations on this page">
					<p>Choose an earlier page.</p>
				</Empty>
			{:else}
				<Empty title="No nation standings yet">
					<p>Drivers with a country set will appear here once they race.</p>
				</Empty>
			{/if}
			<PaginationControls
				pagination={data.nations.pagination}
				label="nations"
			/>
		{:else if data.view === 'teams' && data.teams}
			{#if data.teams.items.length}
				<TableFrame appearance="data">
					<Table.Root aria-label="Team standings">
						<Table.Header>
							<Table.Row>
								<Table.Head class="w-14">#</Table.Head>
								<Table.Head class="w-full">Team</Table.Head>
								<Table.Head class="hidden text-right sm:table-cell">
									Drivers
								</Table.Head>
								<Table.Head class="text-right">Points</Table.Head>
								<Table.Head
									class="hidden text-right md:table-cell"
									title="Average Safety Rating"
								>
									Avg SR
								</Table.Head>
								<Table.Head class="text-right">Wins</Table.Head>
								<Table.Head class="hidden text-right sm:table-cell">
									Podiums
								</Table.Head>
								<Table.Head class="hidden text-right md:table-cell">
									Races
								</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each data.teams.items as row (row.team.id)}
								<Table.Row>
									<Table.Cell class="tabular-nums text-muted-foreground">
										{row.position}
									</Table.Cell>
									<Table.Cell class="max-w-0">
										<a
											href="/teams/{row.team.id}"
											class="group flex w-fit max-w-full min-w-0 items-center gap-2"
										>
											<span
												class="truncate font-semibold text-foreground group-hover:underline"
											>
												{row.team.name}
											</span>
											{#if row.team.tag}
												<Badge
													variant="outline"
													class="shrink-0 font-mono text-[11px] text-muted-foreground"
												>
													{row.team.tag}
												</Badge>
											{/if}
										</a>
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums text-muted-foreground sm:table-cell"
									>
										{row.drivers.toLocaleString()}
									</Table.Cell>
									<Table.Cell class="text-right font-semibold tabular-nums">
										{row.points.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class={[
											'hidden text-right font-mono font-semibold tabular-nums md:table-cell',
										]}
									>
										<SafetyRating value={row.avg_safety_rating} />
									</Table.Cell>
									<Table.Cell class="text-right tabular-nums">
										{row.wins.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums sm:table-cell"
									>
										{row.podiums.toLocaleString()}
									</Table.Cell>
									<Table.Cell
										class="hidden text-right tabular-nums text-muted-foreground md:table-cell"
									>
										{row.races.toLocaleString()}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</TableFrame>
			{:else if data.teams.pagination.total_items > 0}
				<Empty title="No teams on this page">
					<p>Choose an earlier page.</p>
				</Empty>
			{:else}
				<Empty title="No team standings yet">
					<p>Active teams will appear here once their members race.</p>
				</Empty>
			{/if}
			<PaginationControls pagination={data.teams.pagination} label="teams" />
		{:else if data.drivers}
			{#if data.drivers.items.length}
				<StandingsTable standings={data.drivers.items} />
			{:else if data.drivers.pagination.total_items > 0}
				<Empty title="No drivers on this page">
					<p>Choose an earlier page.</p>
				</Empty>
			{:else}
				<Empty title="No results yet"><p>Join the server and race.</p></Empty>
			{/if}
			<PaginationControls
				pagination={data.drivers.pagination}
				label="drivers"
			/>
		{/if}
	</div>
</main>
