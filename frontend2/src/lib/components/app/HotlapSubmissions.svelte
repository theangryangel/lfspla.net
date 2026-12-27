<script lang="ts">
	import DateTime from '#lib/components/app/DateTime.svelte';
	import { page } from '$app/state';
	import { LfsplanetApiError } from '@lfsplanet/sdk';
	import {
		apiErrorMessage,
		createApi,
		useApi,
		type Hotlap,
		type HotlapState,
		type PaginatedResponseHotlap,
		type HotlapListColumn,
		type Ordering,
	} from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { delta, hotlapStates, lapTime, steeringLabels } from '#lib/format.js';

	import DownloadIcon from '@lucide/svelte/icons/download';
	import InfoIcon from '@lucide/svelte/icons/info';
	import LoaderCircleIcon from '@lucide/svelte/icons/loader-circle';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { invalidate } from '$app/navigation';

	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import Empty from '#lib/components/app/Empty.svelte';

	import { useSession } from '#lib/session.svelte.js';

	import PaginationControls from '#lib/components/app/PaginationControls.svelte';
	import SortableHead from '#lib/components/app/SortableHead.svelte';

	const api = useApi();
	const backgroundApi = createApi(undefined, { progress: false });
	const POLL_DELAYS_MS = [1500, 2000, 3000, 5000];

	let {
		hotlaps: submissions,
		showEra = true,
	}: {
		hotlaps: PaginatedResponseHotlap | null;
		showEra?: boolean;
	} = $props();

	const session = useSession();
	/** The submission being withdrawn, and why the last attempt did not work. */
	let removing = $state<number | null>(null);
	let removeError = $state('');
	let refreshError = $state('');
	let confirmOpen = $state(false);
	let removeTarget = $state<Hotlap | null>(null);
	let validating = $state<number | null>(null);
	let validateError = $state('');
	const busy = $derived(removing !== null || validating !== null);

	async function validate(hotlap: Hotlap) {
		if (busy) return;
		validating = hotlap.id;
		validateError = '';
		refreshError = '';
		try {
			await api.hotlaps.validateForTesting({
				'X-CSRF-Token': session.me.csrf_token,
				hotlap: hotlap.id,
			});
			try {
				await invalidate('app:hotlaps');
			} catch {
				refreshError =
					'Your change was saved, but the list could not refresh. Please reload.';
			}
		} catch (error) {
			validateError =
				error instanceof LfsplanetApiError
					? apiErrorMessage(error)
					: 'The submission could not be validated.';
		} finally {
			validating = null;
		}
	}

	const replayName = (hotlap: Hotlap) =>
		hotlap.spr?.original_filename ??
		`${hotlap.track} / ${hotlap.vehicle ?? hotlap.submission?.raw_vehicle_name}`;

	/**
	 * Withdraws one submission, in whatever state it reached.
	 *
	 * Uploads are capped per player while they are being processed, so removing
	 * a rejected replay is also how a driver makes room for the next one.
	 */
	async function remove(target: Hotlap | null = removeTarget) {
		if (!target || busy) return;
		removing = target.id;
		removeError = '';
		refreshError = '';
		try {
			await api.hotlaps.remove({
				'X-CSRF-Token': session.me.csrf_token,
				hotlap: target.id,
			});
			if (removeTarget?.id === target.id) {
				confirmOpen = false;
				removeTarget = null;
			}
			try {
				await invalidate('app:hotlaps');
			} catch {
				refreshError =
					'Your change was saved, but the list could not refresh. Please reload.';
			}
		} catch (error) {
			removeError =
				error instanceof LfsplanetApiError
					? apiErrorMessage(error)
					: 'The submission could not be removed.';
		} finally {
			removing = null;
		}
	}

	const hotlaps = $derived(submissions?.items ?? []);
	const pendingIds = $derived(
		hotlaps
			.filter((hotlap) => hotlap.state === 'pending')
			.map((hotlap) => hotlap.id),
	);

	let previousStates = new Map<number, HotlapState>();
	let recentOutcomes = $state<Record<number, 'valid' | 'invalid'>>({});

	$effect(() => {
		const timeouts: ReturnType<typeof setTimeout>[] = [];
		for (const hotlap of hotlaps) {
			if (
				previousStates.get(hotlap.id) === 'pending' &&
				(hotlap.state === 'valid' || hotlap.state === 'invalid')
			) {
				recentOutcomes[hotlap.id] = hotlap.state;
				const id = hotlap.id;
				timeouts.push(
					setTimeout(() => {
						delete recentOutcomes[id];
					}, 10_000),
				);
			}
		}
		previousStates = new Map(
			hotlaps.map((hotlap) => [hotlap.id, hotlap.state]),
		);
		return () => {
			for (const timer of timeouts) clearTimeout(timer);
		};
	});

	$effect(() => {
		const ids = pendingIds;
		if (!ids.length) return;

		let cancelled = false;
		let step = 0;
		let timer: ReturnType<typeof setTimeout> | null = null;

		const clear = () => {
			if (timer !== null) {
				clearTimeout(timer);
				timer = null;
			}
		};

		const schedule = (delay: number) => {
			clear();
			if (cancelled || document.hidden) return;
			timer = setTimeout(() => {
				void poll();
			}, delay);
		};

		const poll = async () => {
			if (cancelled || document.hidden) return;
			const results = await Promise.all(
				ids.map(async (id) => {
					try {
						const detail = await backgroundApi.hotlaps.getHotlap({
							hotlap: id,
						});
						return detail.state !== 'pending';
					} catch (error) {
						return (
							error instanceof LfsplanetApiError && error.statusCode === 404
						);
					}
				}),
			);
			if (cancelled) return;
			if (results.some(Boolean)) {
				step = 0;
				try {
					await invalidate('app:hotlaps');
				} catch {
					refreshError = 'The list could not refresh. Please reload.';
				}
				schedule(POLL_DELAYS_MS[0]);
				return;
			}
			const delay = POLL_DELAYS_MS[Math.min(step, POLL_DELAYS_MS.length - 1)];
			step += 1;
			schedule(delay);
		};

		const onVisibility = () => {
			if (document.hidden) {
				clear();
			} else {
				step = 0;
				void poll();
			}
		};

		document.addEventListener('visibilitychange', onVisibility);
		schedule(POLL_DELAYS_MS[0]);

		return () => {
			cancelled = true;
			clear();
			document.removeEventListener('visibilitychange', onVisibility);
		};
	});
	const column = $derived(
		((page.url.searchParams.get('column') ?? '') ||
			'submitted') as HotlapListColumn,
	);
	const order = $derived(
		((page.url.searchParams.get('order') ?? '') || 'desc') as Ordering,
	);
</script>

{#snippet details(hotlap: Hotlap)}
	<Dialog.Root>
		<Dialog.Trigger>
			{#snippet child({ props })}
				<Button
					{...props}
					variant="ghost"
					size="icon"
					aria-label="Details for {replayName(hotlap)}"
				>
					<InfoIcon />
				</Button>
			{/snippet}
		</Dialog.Trigger>
		<Dialog.Content
			class="max-h-[calc(100dvh-4rem)] overflow-y-auto sm:max-w-lg"
		>
			<Dialog.Header class="pr-8">
				<Dialog.Title>Submission details</Dialog.Title>
				<Dialog.Description>
					{hotlap.era_title} / {hotlap.track} / {hotlap.vehicle ||
						hotlap.submission?.raw_vehicle_name ||
						'Unknown vehicle'}
				</Dialog.Description>
			</Dialog.Header>
			<dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-3 text-sm">
				<dt class="text-muted-foreground">Submitted</dt>
				<dd><DateTime value={hotlap.created_at} /></dd>
				<dt class="text-muted-foreground">Lap time</dt>
				<dd class="font-mono font-semibold tabular-nums">
					{lapTime(hotlap.lap_time_ms)}
				</dd>
				<dt class="text-muted-foreground">Rank</dt>
				<dd class="tabular-nums">{hotlap.position ?? '-'}</dd>
				<dt class="text-muted-foreground">To WR</dt>
				<dd class="font-mono tabular-nums">
					{delta(hotlap.distance_to_world_record_ms)}
				</dd>
				<dt class="text-muted-foreground">Controller</dt>
				<dd>{steeringLabels[hotlap.steering]}</dd>
				<dt class="text-muted-foreground">File</dt>
				<dd class="break-all">{hotlap.spr?.original_filename ?? '-'}</dd>
				<dt class="text-muted-foreground">Status</dt>
				<dd>
					<Badge variant={hotlapStates[hotlap.state].variant}>
						{hotlapStates[hotlap.state].label}
					</Badge>
					{#if hotlap.submission?.error_detail}<p
							class="mt-1 break-words text-muted-foreground"
						>
							{hotlap.submission.error_detail}
						</p>{/if}
				</dd>
				<dt class="text-muted-foreground">Contributes to</dt>
				<dd class="flex flex-wrap gap-1">
					{#each hotlap.contributes_to ?? [] as ranking (ranking.id)}
						<Badge
							variant="outline"
							href={`/hotlaps/${hotlap.era_id}/rankings/${encodeURIComponent(ranking.id)}`}
						>
							{ranking.title}
						</Badge>
					{:else}<span class="text-muted-foreground">-</span>{/each}
				</dd>
			</dl>
			{#if session.me.allow_test_validation && hotlap.state !== 'valid'}
				<Dialog.Footer>
					<Button
						variant="outline"
						disabled={busy || !hotlap.vehicle}
						onclick={() => validate(hotlap)}
					>
						{validating === hotlap.id ? 'Validating...' : 'Force validate'}
					</Button>
				</Dialog.Footer>
			{/if}
		</Dialog.Content>
	</Dialog.Root>
{/snippet}

{#if refreshError}<p role="alert" class="text-destructive">
		{refreshError}
	</p>{/if}
{#if !session.signedIn}
	<Empty title="Sign in to see your submissions">
		<p>Your uploaded replays and their validation results appear here.</p>
		<Button onclick={session.signIn}>Sign in with LFS</Button>
	</Empty>
{:else if submissions === null}
	<Empty title="Submissions are unavailable">
		<p>Please try again shortly.</p>
	</Empty>
{:else}
	<div class="space-y-3">
		{#if validateError || (removeError && !confirmOpen)}
			<p
				class="rounded-sm border border-destructive/40 px-4 py-3 text-sm text-destructive"
				role="alert"
			>
				{validateError || removeError}
			</p>
		{/if}
		{#if hotlaps.length}
			<TableFrame appearance="data">
				<div class="[&_caption]:px-4 [&_caption]:pb-4">
					<Table.Root aria-label="My hotlap submissions">
						<Table.Header>
							<Table.Row>
								<SortableHead
									column="submitted"
									label="Submitted"
									activeColumn={column}
									{order}
								/>
								<Table.Head>
									{showEra ? 'Era / Track / Vehicle' : 'Track / Vehicle'}
								</Table.Head>
								<Table.Head class="text-center">#</Table.Head>
								<SortableHead
									column="lap_time"
									label="Lap time"
									activeColumn={column}
									{order}
								/>
								<Table.Head>To WR</Table.Head>
								<Table.Head>Status</Table.Head>
								<Table.Head><span class="sr-only">Actions</span></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each hotlaps as hotlap (hotlap.id)}
								{@const isRecord =
									hotlap.state === 'valid' && hotlap.position === 1}
								<Table.Row
									class={[
										'transition-colors duration-500',
										recentOutcomes[hotlap.id] === 'valid' && 'bg-time-pb/10',
										recentOutcomes[hotlap.id] === 'invalid' &&
											'bg-destructive/10',
									]}
								>
									<Table.Cell class="text-muted-foreground">
										<DateTime value={hotlap.created_at} />
									</Table.Cell>
									<Table.Cell
										title={hotlap.spr?.original_filename ?? undefined}
									>
										{#if hotlap.vehicle}
											<a
												class="font-medium hover:underline"
												href={`/hotlaps/${hotlap.era_id}/charts/${encodeURIComponent(hotlap.track)}/${encodeURIComponent(hotlap.vehicle)}`}
											>
												{#if showEra}{hotlap.era_title} /
												{/if}{hotlap.track} / {hotlap.vehicle}
											</a>
										{:else}
											{#if showEra}{hotlap.era_title} /
											{/if}{hotlap.track} / {hotlap.submission
												?.raw_vehicle_name ?? 'Unknown vehicle'}
										{/if}
									</Table.Cell>
									<Table.Cell
										class="text-center tabular-nums {isRecord
											? 'font-semibold text-time-best'
											: ''}"
									>
										{hotlap.position ?? '-'}
									</Table.Cell>
									<Table.Cell
										class="font-mono font-semibold tabular-nums {isRecord
											? 'text-time-best'
											: ''}"
									>
										{lapTime(hotlap.lap_time_ms)}
									</Table.Cell>
									<Table.Cell
										class="font-mono text-muted-foreground tabular-nums"
									>
										{#if hotlap.state === 'valid' && !isRecord && hotlap.distance_to_world_record_ms !== null && hotlap.distance_to_world_record_ms !== undefined}
											{delta(hotlap.distance_to_world_record_ms)}
										{:else}
											-
										{/if}
									</Table.Cell>
									<Table.Cell>
										<Badge variant={hotlapStates[hotlap.state].variant}>
											{#if hotlap.state === 'pending'}<LoaderCircleIcon
													class="size-3 animate-spin"
													aria-hidden="true"
												/>Validating{:else}{hotlapStates[hotlap.state]
													.label}{/if}
										</Badge>
										{#if hotlap.submission?.error_detail}
											<p
												class="mt-1 max-w-xs whitespace-normal text-sm text-destructive"
											>
												{hotlap.submission.error_detail}
											</p>
										{/if}
									</Table.Cell>
									<Table.Cell>
										<div class="flex items-center gap-1">
											{#if hotlap.spr?.url}
												<Button
													variant="ghost"
													size="icon"
													href={hotlap.spr.url}
													aria-label="Download {replayName(hotlap)}"
												>
													<DownloadIcon />
												</Button>
											{/if}
											{@render details(hotlap)}
											<Button
												variant="ghost"
												size="icon"
												disabled={busy}
												aria-label="Remove {replayName(hotlap)}"
												onclick={() => {
													if (hotlap.state === 'invalid') {
														void remove(hotlap);
													} else {
														removeTarget = hotlap;
														removeError = '';
														confirmOpen = true;
													}
												}}
											>
												{#if removing === hotlap.id}
													<LoaderCircleIcon
														class="animate-spin text-destructive"
													/>
												{:else}
													<Trash2Icon class="text-destructive" />
												{/if}
											</Button>
										</div>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</div>
			</TableFrame>
		{:else}
			<Empty
				title={submissions.pagination.total_items
					? 'No submissions on this page'
					: 'No submissions yet'}
			>
				<p>
					{submissions.pagination.total_items
						? 'Choose an earlier page below.'
						: 'Uploaded replays will appear here with their validation results.'}
				</p>
			</Empty>
		{/if}
		<PaginationControls
			pagination={submissions.pagination}
			label="submissions"
		/>
	</div>
{/if}

<Dialog.Root bind:open={confirmOpen}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>Are you sure?</Dialog.Title>
			<Dialog.Description>
				Remove {removeTarget ? replayName(removeTarget) : 'this submission'}?
				This cannot be undone.
			</Dialog.Description>
		</Dialog.Header>
		{#if removeError}
			<p role="alert" class="text-sm text-destructive">{removeError}</p>
		{/if}
		<Dialog.Footer>
			<Button
				variant="outline"
				disabled={busy}
				onclick={() => {
					confirmOpen = false;
				}}
			>
				Cancel
			</Button>
			<Button variant="destructive" disabled={busy} onclick={() => remove()}>
				{removing !== null ? 'Removing...' : 'Remove submission'}
			</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
