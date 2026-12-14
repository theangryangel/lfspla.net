<script lang="ts">
	import { afterNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { useApi, type PaginatedResponseCombination } from '#lib/api.js';
	import type { ChartFinderRequest } from '#lib/picker.js';
	import type { FilterDefinition } from '#lib/filter-bar.js';
	import FilterBar from './FilterBar.svelte';
	import ChoiceSelect from './ChoiceSelect.svelte';
	import Empty from './Empty.svelte';
	import PaginationControls from './PaginationControls.svelte';
	import { Button } from '#lib/components/ui/button/index.js';

	let {
		era,
		onSelect,
	}: { era: string; onSelect: (track: string, vehicle: string) => void } =
		$props();
	const api = useApi();
	let visible = $state(false);
	let mode = $state<'unclaimed' | 'fewest' | 'most'>('fewest');
	let filters = $state<Record<string, string>>({ track: '', vehicle: '' });
	let currentPage = $state(1);
	let response = $state<PaginatedResponseCombination | null>(null);
	let loading = $state(false);
	let failed = $state(false);
	let retry = $state(0);
	let opener: HTMLElement | null = null;

	export function open(request: ChartFinderRequest = {}) {
		opener = request.from ?? null;
		mode = request.mode ?? 'fewest';
		filters = { track: '', vehicle: '' };
		currentPage = 1;
		visible = true;
	}
	afterNavigate(() => {
		const value = page.url.searchParams.get('find_chart');
		if (value !== 'unclaimed' && value !== 'fewest' && value !== 'most') return;
		open({ mode: value });
		const url = new URL(page.url.href);
		url.searchParams.delete('find_chart');
		void goto(url, { replace: true, reset: false });
	});
	const definitions: FilterDefinition[] = $derived([
		{
			key: 'track',
			label: 'Track',
			loadOptions: async (query, signal) => {
				const result = await api.tracks.listEraTracks(
					{ era, vehicle: filters.vehicle || undefined },
					{ abortSignal: signal },
				);
				const term = query.toLowerCase();
				return result.items
					.filter((track) =>
						`${track.code} ${track.name}`.toLowerCase().includes(term),
					)
					.map((track) => ({
						value: track.code,
						label: `${track.name} (${track.code})`,
					}));
			},
		},
		{
			key: 'vehicle',
			label: 'Vehicle',
			loadOptions: async (query, signal) => {
				const result = await api.vehicles.listEraVehicles(
					{ era, track: filters.track || undefined, q: query, limit: 100 },
					{ abortSignal: signal },
				);
				return result.items.map((vehicle) => ({
					value: vehicle.code,
					label: `${vehicle.name} (${vehicle.code})`,
				}));
			},
		},
	]);
	$effect(() => {
		const controller = new AbortController();
		const request = {
			era,
			track: filters.track || undefined,
			vehicle: filters.vehicle || undefined,
			column: 'participants' as const,
			order: mode === 'most' ? ('desc' as const) : ('asc' as const),
			max_participants: mode === 'unclaimed' ? 0 : undefined,
			page: currentPage,
			per_page: 5,
		};
		void retry;
		failed = false;
		if (!visible) {
			response = null;
			loading = false;
			return;
		}
		loading = true;
		api.eras
			.listEraCombinations(request, { abortSignal: controller.signal })
			.then((result) => {
				if (!controller.signal.aborted) response = result;
			})
			.catch(() => {
				if (!controller.signal.aborted) {
					response = null;
					failed = true;
				}
			})
			.finally(() => {
				if (!controller.signal.aborted) loading = false;
			});
		return () => controller.abort();
	});
</script>

<Dialog.Root bind:open={visible}>
	<Dialog.Content
		class="max-h-[90dvh] gap-4 overflow-y-auto sm:max-w-2xl"
		onCloseAutoFocus={(event) => {
			if (opener?.isConnected) {
				event.preventDefault();
				opener.focus({ preventScroll: true });
			}
			opener = null;
		}}
	>
		<Dialog.Header class="pr-8">
			<Dialog.Title>Find your next hotlap</Dialog.Title>
			<Dialog.Description>
				Find an unclaimed record or choose how much competition to take on.
			</Dialog.Description>
		</Dialog.Header>
		<ChoiceSelect
			label="Chart competition"
			value={mode}
			options={[
				{ value: 'unclaimed', label: 'Unclaimed charts' },
				{ value: 'fewest', label: 'Fewest drivers' },
				{ value: 'most', label: 'Most drivers' },
			]}
			onValueChange={(value) => {
				mode = value as typeof mode;
				currentPage = 1;
			}}
			class="w-full sm:w-48"
		/>
		<FilterBar
			{filters}
			{definitions}
			loading={false}
			label="Chart discovery filters"
			onApply={async (values) => {
				filters = { ...filters, ...values };
				currentPage = 1;
			}}
		/>
		<div aria-live="polite" aria-busy={loading} class="min-h-40">
			{#if loading && !response}<p
					class="py-10 text-center text-muted-foreground"
					role="status"
				>
					Finding charts...
				</p>
			{:else if failed}<Empty title="Charts unavailable">
					<Button variant="outline" onclick={() => retry++}>Try again</Button>
				</Empty>
			{:else if response?.items.length}
				{#if loading}<p class="sr-only" role="status">Finding charts...</p>{/if}
				<ul
					class={[
						'divide-y rounded-lg border transition-opacity',
						loading && 'opacity-60',
					]}
				>
					{#each response.items as chart (`${chart.track.code}/${chart.vehicle.code}`)}
						<li>
							<a
								href={`/hotlaps/${encodeURIComponent(era)}/charts/${encodeURIComponent(chart.track.code)}/${encodeURIComponent(chart.vehicle.code)}`}
								class="flex items-center justify-between gap-4 p-3 hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring"
								onclick={(event) => {
									if (
										event.ctrlKey ||
										event.metaKey ||
										event.shiftKey ||
										event.altKey ||
										event.button !== 0
									)
										return;
									event.preventDefault();
									visible = false;
									onSelect(chart.track.code, chart.vehicle.code);
								}}
							>
								<span class="min-w-0">
									<span class="block font-medium">
										{chart.track.name} / {chart.vehicle.name}
									</span><span class="mt-1 block text-xs text-muted-foreground">
										{chart.track.code} / {chart.vehicle.code}
									</span>
								</span>
								<span class="shrink-0 text-sm tabular-nums">
									{chart.participants === 0
										? 'Unclaimed'
										: `${chart.participants.toLocaleString()} ${chart.participants === 1 ? 'driver' : 'drivers'}`}
								</span>
							</a>
						</li>
					{/each}
				</ul>
			{:else}<Empty title="No matching charts">
					<p>Try another competition level or remove a filter.</p>
				</Empty>{/if}
		</div>
		{#if response}<PaginationControls
				pagination={response.pagination}
				label="charts"
				onPageChange={(page) => (currentPage = page)}
			/>{/if}
	</Dialog.Content>
</Dialog.Root>
