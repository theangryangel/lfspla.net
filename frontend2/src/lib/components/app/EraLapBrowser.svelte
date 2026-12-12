<script lang="ts">
	import { page } from '$app/state';
	import HotlapActivity from '#lib/components/app/HotlapActivity.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import FindChartButton from '#lib/components/app/FindChartButton.svelte';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import { steeringLabels } from '#lib/format.js';
	import { setQuery } from '#lib/query.js';
	import { useSession } from '#lib/session.svelte.js';
	import type { EraSummary } from '#lib/api.js';
	let {
		era,
		eras,
		countries,
		refreshKey,
	}: {
		era: EraSummary;
		eras: EraSummary[];
		countries: { code: string; name: string }[];
		refreshKey?: unknown;
	} = $props();
	const session = useSession();
	const filters = $derived(
		Object.fromEntries(
			[
				'world_records',
				'mine',
				'lfs_username',
				'track',
				'vehicle',
				'country',
				'controller',
				'submitted_from',
				'submitted_before',
			].map((key) => [key, page.url.searchParams.get(key) ?? '']),
		),
	);
	const lapFilters = $derived(
		Object.fromEntries(
			Object.entries(filters).filter(
				([key, value]) => value && key !== 'world_records' && key !== 'mine',
			),
		),
	);
	const definitions: FilterDefinition[] = $derived([
		{ key: 'submitted', label: 'Submission date', dateRange: true },
		{ key: 'lfs_username', label: 'Driver', placeholder: 'LFS username' },
		{ key: 'track', label: 'Track', placeholder: 'Track code, e.g. BL1' },
		{ key: 'vehicle', label: 'Vehicle', placeholder: 'Vehicle code or mod ID' },
		{
			key: 'country',
			label: 'Nation',
			options: countries.map((country) => ({
				value: country.code,
				label: country.name,
			})),
		},
		{
			key: 'controller',
			label: 'Controller',
			options: Object.entries(steeringLabels).map(([value, label]) => ({
				value,
				label,
			})),
		},
	]);
	const worldRecords = $derived(filters.world_records === 'true');
	const mine = $derived(session.signedIn && filters.mine === 'true');
	const scopes = $derived([
		{ key: 'all', label: 'All laps', active: !worldRecords && !mine },
		{ key: 'world_records', label: 'World records', active: worldRecords },
		...(session.signedIn
			? [{ key: 'mine', label: 'My laps', active: mine }]
			: []),
	]);
	function changeScope(key: string) {
		return setQuery({
			...(key === 'all'
				? { world_records: '', mine: '' }
				: { [key]: filters[key] === 'true' ? '' : 'true' }),
			page: '',
		});
	}
</script>

<div class="racing-data min-w-0 space-y-4">
	<div class="flex flex-wrap items-start gap-3">
		<div class="min-w-0 flex-1">
			<FilterBar
				{filters}
				{definitions}
				loading={false}
				label="Lap filters"
				onApply={(values) => setQuery({ ...values, page: '' })}
			/>
		</div>
		<div
			class="ml-auto flex max-w-full flex-wrap items-center justify-end gap-2"
		>
			<div
				role="group"
				aria-label="Lap scope filters"
				class="inline-flex max-w-full items-center rounded-lg border border-input bg-background/60"
			>
				{#each scopes as scope, index (scope.key)}
					<button
						type="button"
						aria-pressed={scope.active}
						onclick={() => changeScope(scope.key)}
						class={[
							'inline-flex min-h-8 cursor-pointer items-center justify-center px-3 text-sm font-medium transition-colors focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-ring',
							index > 0 && 'border-l border-input',
							index === 0 && 'rounded-l-lg',
							index === scopes.length - 1 && 'rounded-r-lg',
							scope.active
								? 'bg-accent text-accent-foreground'
								: 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
						]}
					>
						{scope.label}
					</button>
				{/each}
			</div>
			<FindChartButton />
		</div>
	</div>

	<HotlapActivity
		title="All laps"
		hideTitle
		eraId={era.id}
		{eras}
		{refreshKey}
		{lapFilters}
		filterMode
		showDownloads
		perPage={25}
		appearance="data"
	/>
</div>
