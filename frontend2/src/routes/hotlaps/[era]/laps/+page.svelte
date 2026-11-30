<script lang="ts">
	import { page } from '$app/state';
	import HotlapActivity from '#lib/components/app/HotlapActivity.svelte';
	import FilterBar from '#lib/components/app/FilterBar.svelte';
	import FindChartButton from '#lib/components/app/FindChartButton.svelte';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import { steeringLabels } from '#lib/format.js';
	import { setQuery } from '#lib/query.js';
	import { useSession } from '#lib/session.svelte.js';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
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
		{ key: 'world_records', label: 'World records only', boolean: true },
		...(session.signedIn
			? [{ key: 'mine', label: 'My laps only', boolean: true }]
			: []),
		{ key: 'lfs_username', label: 'Driver', placeholder: 'LFS username' },
		{ key: 'track', label: 'Track', placeholder: 'Track code, e.g. BL1' },
		{ key: 'vehicle', label: 'Vehicle', placeholder: 'Vehicle code or mod ID' },
		{
			key: 'country',
			label: 'Nation',
			options: data.countries.map((country) => ({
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
</script>

<div class="racing-data min-w-0 space-y-4">
	<div class="flex flex-wrap items-start gap-2">
		<div class="min-w-0 flex-1">
			<FilterBar
				{filters}
				{definitions}
				loading={false}
				label="Lap filters"
				onApply={(values) => setQuery({ ...values, page: '' })}
			/>
		</div>
		<FindChartButton />
	</div>
	<HotlapActivity
		title="All laps"
		hideTitle
		eraId={data.era.id}
		eras={data.eras}
		refreshKey={data}
		{lapFilters}
		filterMode
		showDownloads
		perPage={25}
		appearance="data"
	/>
</div>
