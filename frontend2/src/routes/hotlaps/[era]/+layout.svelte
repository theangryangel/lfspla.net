<script lang="ts">
	import type { Snippet } from 'svelte';
	import type {
		HotLapDiscipline,
		PersonalRankingEntry,
		NationRankingEntry,
		TeamRankingEntryResponse,
	} from '#lib/api.js';
	import { goto, afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import CombinationProvider from '#lib/components/app/CombinationProvider.svelte';
	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import RankingPicker from '#lib/components/app/RankingPicker.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import Flag from '#lib/components/app/Flag.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import CheckIcon from '@lucide/svelte/icons/check';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import EraIdentity from '#lib/components/app/EraIdentity.svelte';
	import CombinationCard from '#lib/components/app/CombinationCard.svelte';
	import { delta } from '#lib/format.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps & { children: Snippet } = $props();
	const base = $derived(`/hotlaps/${data.era.id}`);
	const eraGroups = $derived([
		{
			label: 'Open eras',
			eras: [...data.eras].reverse().filter((era) => era.open),
		},
		{
			label: 'Historical eras',
			eras: [...data.eras].reverse().filter((era) => !era.open),
		},
	]);

	function eraHref(id: string) {
		const url = new URL(page.url.href);
		const segments = url.pathname.split('/');
		segments[2] = encodeURIComponent(id);
		url.pathname = segments.join('/');
		return url.pathname + url.search + url.hash;
	}
	const navigation = $derived([
		{ label: 'Overview', href: base, exact: true },
		{ label: 'All laps', href: `${base}/laps` },
		{ label: 'Charts', href: `${base}/charts` },
		{ label: 'Rankings', href: `${base}/rankings` },
		{ label: 'My submissions', href: `${base}/submissions` },
	]);
	let rankingPicker = $state<RankingPicker | null>(null);
	const onRanking = $derived(
		page.route.id?.startsWith('/hotlaps/[era]/rankings/[rank]') ?? false,
	);
	const driverLeaders = $derived(
		onRanking
			? ((page.data.players?.entries ?? []) as PersonalRankingEntry[]).filter(
					(row) => row.position === 1,
				)
			: [],
	);
	const nationLeaders = $derived(
		onRanking
			? ((page.data.nations?.entries ?? []) as NationRankingEntry[]).filter(
					(row) => row.position === 1,
				)
			: [],
	);
	const teamLeaders = $derived(
		onRanking
			? ((page.data.teams?.entries ?? []) as TeamRankingEntryResponse[]).filter(
					(row) => row.position === 1,
				)
			: [],
	);
	const onChart = $derived(
		page.route.id === '/hotlaps/[era]/charts/[track]/[vehicle]',
	);
	const onSubmissions = $derived(
		page.route.id === '/hotlaps/[era]/submissions',
	);
	const onRankingIndex = $derived(page.route.id === '/hotlaps/[era]/rankings');
	// Support bookmarks to the former chart, ranking picker, and upload entry points.
	afterNavigate(({ shallow, to }) => {
		if (shallow) return;
		const url = new URL((to?.url ?? page.url).href);
		if (url.searchParams.get('upload') === '1') {
			void goto(`${base}/submissions`, { replace: true });
			return;
		}
		const value = url.searchParams.get('discipline');
		const discipline: HotLapDiscipline | undefined =
			value === 'circuit' || value === 'drag' ? value : undefined;
		const mode = url.searchParams.get('picker');
		if (mode === 'charts') {
			void goto(
				`${base}/charts${discipline ? `?discipline=${discipline}` : ''}`,
				{ replace: true },
			);
			return;
		} else if (mode === 'rankings') {
			const query = new URLSearchParams();
			const search = url.searchParams.get('q');
			if (search) query.set('q', search);
			void goto(`${base}/rankings${query.size ? `?${query}` : ''}`, {
				replace: true,
			});
			return;
		} else return;
	});

	function showChart(track: string, vehicle: string) {
		const filters = new URLSearchParams();
		if (onChart) {
			for (const key of ['country', 'controller', 'per_page']) {
				const value = page.url.searchParams.get(key);
				if (value !== null) filters.set(key, value);
			}
		}
		const search = filters.toString();
		return goto(
			`${base}/charts/${encodeURIComponent(track)}/${encodeURIComponent(vehicle)}${search ? `?${search}` : ''}`,
		);
	}
</script>

{#snippet eraActions()}
	{#if data.era.open}
		<a
			href={`${base}/submissions`}
			class="racing-tab inline-flex items-center gap-1.5 border-b-2 border-transparent py-3 whitespace-nowrap text-foreground transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
		>
			<UploadIcon class="size-4" aria-hidden="true" />
			Upload replays
		</a>
	{/if}
	<EraIdentity stats={data.eraStats} class="hidden self-stretch 2xl:flex" />
{/snippet}

{#snippet eraMark()}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger
			aria-label={`${data.era.title} Hotlaps: choose an era`}
			class="racing-section-title flex max-w-full items-center gap-2 text-left hover:text-muted-foreground focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-ring"
		>
			<span class="min-w-0 break-words">{data.era.title} Hotlaps</span>
			<ChevronDownIcon class="size-4 shrink-0" aria-hidden="true" />
		</DropdownMenu.Trigger>
		<DropdownMenu.Content
			align="start"
			class="max-h-[min(24rem,var(--bits-dropdown-menu-content-available-height))] max-w-[calc(100vw-2rem)]"
		>
			{#each eraGroups as group (group.label)}
				{#if group.eras.length}
					<DropdownMenu.Group>
						<DropdownMenu.GroupHeading>{group.label}</DropdownMenu.GroupHeading>
						{#each group.eras as era (era.id)}
							<DropdownMenu.Item>
								{#snippet child({ props })}
									<a
										{...props}
										href={eraHref(era.id)}
										aria-current={era.id === data.era.id ? 'true' : undefined}
									>
										<span class="min-w-0 flex-1 break-words">{era.title}</span>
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
{/snippet}

<CombinationProvider era={data.era.id} onSelect={showChart}>
	<main id="main" class="w-full min-w-0 flex-1">
		<SectionBar
			label="Era"
			compact
			items={navigation}
			mark={eraMark}
			actions={eraActions}
		/>
		<div class="border-b 2xl:hidden">
			<EraIdentity stats={data.eraStats} tiles class="grid grid-cols-3" />
		</div>
		{#if onRankingIndex}
			<h1 class="sr-only">Rankings</h1>
		{:else if onSubmissions}
			<h1 class="sr-only">My submissions</h1>
		{:else if page.route.id === '/hotlaps/[era]/laps'}
			<h1 class="sr-only">All laps</h1>
		{:else if page.route.id === '/hotlaps/[era]/charts'}
			<h1 class="sr-only">Charts</h1>
		{:else if onRanking}
			<PageIdentity label="Ranking identity">
				<div class="flex min-h-19 flex-col justify-center py-2">
					<h1 class="min-w-0">
						<Button
							variant="outline"
							type="button"
							aria-haspopup="dialog"
							aria-label={page.data.ranking
								? `${page.data.ranking.title}: choose a ranking`
								: 'Choose a ranking'}
							onclick={(event) => rankingPicker?.open(event.currentTarget)}
							class="h-auto w-full min-w-0 justify-start gap-3 whitespace-normal px-3 py-3 text-left"
						>
							<span class="racing-page-title min-w-0 flex-1 break-words">
								{page.data.ranking?.title ?? 'Choose a ranking'}
							</span>
							<ChevronDownIcon
								class="size-4 shrink-0 text-black dark:text-white"
								aria-hidden="true"
							/>
						</Button>
					</h1>
					<p class="mt-2 text-sm text-muted-foreground">
						{page.data.ranking?.description}
					</p>
				</div>
				{#snippet highlight()}
					{#if driverLeaders.length || nationLeaders.length || teamLeaders.length}
						<div class="grid min-w-0 gap-2 sm:grid-cols-2 lg:flex lg:gap-0">
							{#if driverLeaders.length}
								<RecordHighlight
									title="Leading driver"
									variant="purple"
									class="flex-1 lg:w-72 lg:flex-none lg:px-14"
								>
									<p
										class="text-right font-mono text-sm font-bold tabular-nums sm:text-lg xl:text-2xl"
										aria-label="Handicap"
									>
										{delta(driverLeaders[0].handicap_ms)}
									</p>
									<div class="grid gap-1 text-sm">
										{#each driverLeaders as leader (leader.player.id)}
											<a
												class="flex min-w-0 items-center justify-end gap-2 font-medium hover:underline"
												href={`/drivers/${encodeURIComponent(leader.player.lfs_username)}`}
											>
												<Flag
													code={leader.player.flag_code}
													fallback={leader.player.country_code}
												/>
												<span class="break-words">
													{leader.player.display_name}
												</span>
											</a>
										{/each}
									</div>
								</RecordHighlight>
							{/if}
							{#if nationLeaders.length}
								<RecordHighlight
									title="Leading nation"
									variant="yellow"
									class={'flex-1 lg:w-72 lg:flex-none lg:px-14 ' +
										(driverLeaders.length
											? 'lg:-ml-[var(--highlight-slant)]'
											: '')}
								>
									<p
										class="text-right text-lg font-bold tabular-nums xl:text-2xl"
									>
										{nationLeaders[0].points.toLocaleString()}
										<span class="text-sm font-normal">points</span>
									</p>
									<div class="grid gap-1 text-sm">
										{#each nationLeaders as leader (leader.country_code)}
											<p
												class="flex items-center justify-end gap-2 font-medium"
											>
												<Flag code={leader.country_code} />{leader.country_code}
											</p>
										{/each}
									</div>
								</RecordHighlight>
							{/if}
							{#if teamLeaders.length}
								<RecordHighlight
									title="Leading team"
									variant="yellow"
									class="flex-1 lg:w-72 lg:flex-none lg:px-14"
								>
									<p
										class="text-right text-lg font-bold tabular-nums xl:text-2xl"
									>
										{teamLeaders[0].points.toLocaleString()}
										<span class="text-sm font-normal">points</span>
									</p>
									<div class="grid gap-1 text-sm">
										{#each teamLeaders as leader (leader.team.id)}
											<a
												href={`/teams/${leader.team.id}`}
												class="text-right font-medium break-words hover:underline"
											>
												{leader.team.name}
											</a>
										{/each}
									</div>
								</RecordHighlight>
							{/if}
						</div>
					{/if}
				{/snippet}
			</PageIdentity>
		{:else if onChart}
			<CombinationCard
				era={data.era}
				contributions={page.data.chart?.contributes_to ?? []}
				track={page.data.track}
				vehicle={page.data.vehicle}
				worldRecord={page.data.chart?.world_record ?? null}
			/>
		{/if}
		<div class="mx-auto w-full max-w-screen-2xl p-4 md:p-6">
			{@render children()}
		</div>
	</main>
</CombinationProvider>

<RankingPicker
	bind:this={rankingPicker}
	era={data.era}
	selected={onRanking ? page.data.ranking?.id : undefined}
/>
