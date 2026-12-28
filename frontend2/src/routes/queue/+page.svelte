<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { onMount } from 'svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { useNow } from '#lib/clock.svelte.js';
	import { dateTime } from '#lib/format.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let refreshing = $state(false);
	const queue = $derived(data.queue);
	const hasWaiting = $derived(
		queue !== null &&
			queue.queues.some((item) => item.oldest_ready_at !== null),
	);
	const clock = useNow(() => hasWaiting, 1000);

	async function refresh() {
		if (refreshing) return;
		refreshing = true;
		try {
			await invalidate('app:queue');
		} finally {
			refreshing = false;
		}
	}

	onMount(() => {
		const timer = window.setInterval(() => {
			if (document.visibilityState === 'visible') void refresh();
		}, 15_000);
		return () => window.clearInterval(timer);
	});

	function formatWaitAge(iso: string | null, nowMs: number): string {
		if (iso === null) return '—';
		const seconds = Math.max(0, Math.floor((nowMs - Date.parse(iso)) / 1000));
		if (seconds < 60) return `${seconds}s`;
		const minutes = Math.floor(seconds / 60);
		if (minutes < 60) {
			const remSeconds = seconds % 60;
			return remSeconds > 0 ? `${minutes}m ${remSeconds}s` : `${minutes}m`;
		}
		const hours = Math.floor(minutes / 60);
		const remMinutes = minutes % 60;
		if (hours < 24) {
			return remMinutes > 0 ? `${hours}h ${remMinutes}m` : `${hours}h`;
		}
		const days = Math.floor(hours / 24);
		const remHours = hours % 24;
		return remHours > 0 ? `${days}d ${remHours}h` : `${days}d`;
	}

	function formatWindowLabel(seconds: number): string {
		if (seconds % 3600 === 0) {
			const hours = seconds / 3600;
			return hours === 1 ? 'Last hour' : `Last ${hours}h`;
		}
		if (seconds % 60 === 0) {
			return `Last ${seconds / 60}m`;
		}
		return `Last ${seconds}s`;
	}

	const countFormat = new Intl.NumberFormat('en-GB');
</script>

<main id="main" class="w-full min-w-0 flex-1">
	<div class="mx-auto w-full max-w-screen-2xl space-y-4 p-4 md:p-6">
		<div class="space-y-1">
			<h1 class="racing-page-title">Queues</h1>
			<p class="text-sm text-muted-foreground">
				Updated automatically every 15 seconds{#if queue}
					· Last updated <DateTime value={queue.observed_at} format="time" />
				{/if}. Ready jobs are due now and waiting for a worker. Scheduled jobs
				are intentionally delayed (for example, debounced badge rebuilds or
				retry backoffs).
			</p>
		</div>

		{#if data.error && !queue}
			<div
				role="alert"
				class="flex flex-wrap items-center justify-between gap-3 border-l-2 border-destructive bg-muted/50 px-4 py-3 text-sm"
			>
				<p class="text-destructive">{data.error}</p>
				<Button
					variant="outline"
					size="sm"
					onclick={refresh}
					disabled={refreshing}
				>
					Retry
				</Button>
			</div>
		{:else if queue}
			<TableFrame appearance="data">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Queue</Table.Head>
							<Table.Head class="text-right">Ready</Table.Head>
							<Table.Head class="text-right">Running</Table.Head>
							<Table.Head class="text-right">Scheduled</Table.Head>
							<Table.Head class="text-right">Oldest ready</Table.Head>
							<Table.Head class="text-right">
								{formatWindowLabel(queue.recent_window_seconds)}
							</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each queue.queues as item (item.kind)}
							<Table.Row>
								<Table.Cell class="font-medium text-foreground">
									{item.label}
								</Table.Cell>
								<Table.Cell class="text-right font-semibold tabular-nums">
									{#if item.ready > 0}
										<Badge variant="default">
											{countFormat.format(item.ready)}
										</Badge>
									{:else}
										<span class="text-muted-foreground">0</span>
									{/if}
								</Table.Cell>
								<Table.Cell class="text-right font-semibold tabular-nums">
									{#if item.running > 0}
										<Badge variant="secondary">
											{countFormat.format(item.running)}
										</Badge>
									{:else}
										<span class="text-muted-foreground">0</span>
									{/if}
								</Table.Cell>
								<Table.Cell
									class="text-right tabular-nums text-muted-foreground"
								>
									{countFormat.format(item.scheduled)}
								</Table.Cell>
								<Table.Cell
									class="text-right tabular-nums"
									title={item.oldest_ready_at
										? dateTime(item.oldest_ready_at)
										: undefined}
								>
									{#if item.oldest_ready_at}
										{formatWaitAge(item.oldest_ready_at, clock.ms)}
									{:else}
										<span class="text-muted-foreground">—</span>
									{/if}
								</Table.Cell>
								<Table.Cell class="text-right tabular-nums">
									<div class="flex flex-wrap items-center justify-end gap-1.5">
										<span>
											{countFormat.format(item.completed_recent)} done
										</span>
										{#if item.failed_recent > 0}
											<Badge variant="destructive">
												{countFormat.format(item.failed_recent)} failed
											</Badge>
										{/if}
									</div>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</TableFrame>
		{/if}
	</div>
</main>
