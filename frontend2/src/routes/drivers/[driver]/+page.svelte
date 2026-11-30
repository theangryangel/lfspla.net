<script lang="ts">
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import DriverLinks from '#lib/components/app/DriverLinks.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import Flag from '#lib/components/app/Flag.svelte';
	import CompareButton from '#lib/components/app/CompareButton.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PlayerBadge from '#lib/components/app/PlayerBadge.svelte';
	import HotlapActivity from '#lib/components/app/HotlapActivity.svelte';
	import FactList from '#lib/components/app/FactList.svelte';
	import ZincSummary from '#lib/components/app/zinc/ZincSummary.svelte';
	import ZincRecentRaces from '#lib/components/app/zinc/ZincRecentRaces.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { dateTime } from '#lib/format.js';
	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import { page } from '$app/state';
	import { useSession } from '#lib/session.svelte.js';
	import Pencil from '@lucide/svelte/icons/pencil';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const player = $derived(data.player);
	// Only when it isn't already the name above.
	const showUsername = $derived(
		player.display_name.toLowerCase() !== player.lfs_username.toLowerCase(),
	);
	const session = useSession();
	const ownProfile = $derived(
		session.player?.lfs_username.toLowerCase() ===
			player.lfs_username.toLowerCase(),
	);
	type Tab = 'zinc' | 'hotlaps';
	// Hotlaps first; ZINC only for a driver who has raced but set no laps.
	const defaultTab = $derived<Tab>(
		!player.eras.length && data.zinc?.totals ? 'zinc' : 'hotlaps',
	);
	const tab = $derived.by<Tab>(() => {
		const requested = page.url.searchParams.get('tab');
		return requested === 'zinc' || requested === 'hotlaps'
			? requested
			: defaultTab;
	});
	// Each view starts over: no paging or hotlap view carried across.
	const tabs = $derived(
		(
			[
				{ value: 'hotlaps', label: 'Hotlaps' },
				{ value: 'zinc', label: 'ZINC' },
			] as const
		).map((item) => ({
			label: item.label,
			href:
				item.value === defaultTab
					? page.url.pathname
					: `${page.url.pathname}?tab=${item.value}`,
			current: tab === item.value,
			noscroll: true,
		})),
	);
	const split =
		'grid min-w-0 items-start gap-x-8 gap-y-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]';
	// The profile's headline figures, across disciplines.
	const zinc = $derived(data.zinc?.totals ?? null);
	const highlights = $derived([
		{
			label: 'World records',
			value: player.stats.world_records.toLocaleString(),
			variant: 'purple' as const,
		},
		{
			label: 'Personal bests',
			value: player.stats.personal_bests.toLocaleString(),
			variant: 'cyan' as const,
		},
		{
			label: 'ZINC position',
			value: zinc ? `#${zinc.position}` : '-',
			variant: 'yellow' as const,
		},
		{
			label: 'ZINC points',
			value: zinc ? zinc.points.toLocaleString() : '-',
			variant: 'neutral' as const,
		},
	]);
</script>

{#snippet actions()}
	<div class="flex shrink-0 items-center gap-2">
		{#if ownProfile}<Button
				href="/account/personal"
				variant="outline"
				size="sm"
			>
				<Pencil /> Edit profile
			</Button>{/if}
		<CompareButton driver={player} showLabel />
	</div>
{/snippet}

<!-- A profile is a thing, not a place: its identity is a band. -->
<PageIdentity label="Driver">
	<div class="space-y-2.5 py-2">
		<div class="flex min-w-0 items-center gap-3">
			<div class="flex shrink-0 items-center gap-3">
				<BackLink href="/drivers" label="drivers" />
				<Flag
					code={player.flag_code}
					fallback={player.country_code}
					size="lg"
				/>
			</div>
			<h1 class="racing-page-title min-w-0 break-words">
				{player.display_name}
			</h1>
		</div>
		{#if showUsername || player.badges.length || player.teams.length}
			<div
				class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm text-muted-foreground"
			>
				{#if showUsername}<span class="break-all font-medium">
						{player.lfs_username}
					</span>{/if}
				{#each player.badges as badge (badge.id)}<PlayerBadge {badge} />{/each}
				{#each player.teams as team (team.id)}
					<Badge
						href={`/teams/${team.id}`}
						variant="outline"
						class="h-auto max-w-full whitespace-normal break-words text-left"
						title={team.tag ?? undefined}
					>
						{team.name}{#if team.status === 'disbanded'}
							(disbanded){/if}
					</Badge>
				{/each}
			</div>
		{/if}
		<DriverLinks links={player.profile_links} {actions} />
	</div>
	{#snippet highlight()}
		<div
			class="profile-highlights grid min-w-0 grid-cols-2 gap-2 lg:w-[34rem] lg:gap-x-0 xl:w-[48rem] xl:grid-cols-4"
		>
			{#each highlights as stat (stat.label)}
				<RecordHighlight
					title={stat.label}
					variant={stat.variant}
					class="w-auto px-8 lg:w-auto lg:px-10"
				>
					<p class="text-right text-2xl font-bold tabular-nums sm:text-3xl">
						{stat.value}
					</p>
				</RecordHighlight>
			{/each}
		</div>
	{/snippet}
</PageIdentity>
<!-- A bar of views under the band, as on ZINC's pages: what they did on the
     left of each, the summary beside it (first on a phone). -->
<SectionBar label="Driver record" items={tabs} />
<main
	id="main"
	class="mx-auto w-full min-w-0 max-w-screen-2xl flex-1 p-4 md:p-6"
>
	{#if tab === 'hotlaps'}
		{#if player.eras.length}
			<div class={split}>
				<section
					aria-labelledby="era-summary"
					class="min-w-0 space-y-3 xl:order-2"
				>
					<h3 id="era-summary" class="racing-tab">By era</h3>
					{#each player.eras as era (era.id)}
						<div class="space-y-1">
							<div class="flex items-center justify-between gap-3">
								<a
									href="/hotlaps/{era.id}/rankings"
									class="font-semibold hover:underline"
								>
									{era.title}
								</a>
								<span class="flex items-center gap-2">
									{#each era.badges as playerBadge, i (i)}<PlayerBadge
											badge={playerBadge}
										/>{/each}
								</span>
							</div>
							<FactList
								label="{era.title} record"
								facts={[
									{ label: 'Hotlaps', value: era.hotlaps.toLocaleString() },
									{
										label: 'Personal bests',
										value: era.personal_bests.toLocaleString(),
									},
									{ label: '1st places', value: era.firsts.toLocaleString() },
									{ label: '2nd places', value: era.seconds.toLocaleString() },
									{ label: '3rd places', value: era.thirds.toLocaleString() },
									{
										label: 'Last lap',
										value: dateTime(era.latest_hotlap_at),
									},
								]}
							/>
						</div>
					{/each}
				</section>
				<div class="min-w-0 xl:order-1">
					<HotlapActivity
						title="Hotlaps"
						hideTitle
						nested
						lfsUsername={player.lfs_username}
						eras={data.eras}
						refreshKey={player}
						views={['all', 'world_records']}
						defaultView="all"
						perPage={10}
						appearance="data"
					/>
				</div>
			</div>
		{:else}
			<Empty title="No hotlap record yet">
				<p>This driver has no recorded hotlaps.</p>
			</Empty>
		{/if}
	{:else}
		{#if data.zinc?.totals}
			<div class={split}>
				<section
					aria-labelledby="zinc-record"
					class="min-w-0 space-y-3 xl:order-2"
				>
					<h3 id="zinc-record" class="racing-tab">Record</h3>
					<ZincSummary record={data.zinc} totals={data.zinc.totals} />
				</section>
				<section
					aria-labelledby="zinc-races"
					class="min-w-0 space-y-3 xl:order-1"
				>
					<h3 id="zinc-races" class="racing-tab">Recent races</h3>
					<ZincRecentRaces races={data.zinc.recent_races} />
				</section>
			</div>
		{:else}
			<Empty title="No ZINC races yet">
				<p>
					<a href="/zinc" class="text-primary hover:underline">
						Join the server, earn points, race.
					</a>
				</p>
			</Empty>
		{/if}
	{/if}
</main>

<style>
	@media (min-width: 64rem) {
		.profile-highlights {
			/* The same overlap in every panel, as on the home page. */
			padding-left: var(--highlight-slant);
		}
		.profile-highlights :global(.record-highlight) {
			margin-left: calc(-1 * var(--highlight-slant));
		}
	}
</style>
