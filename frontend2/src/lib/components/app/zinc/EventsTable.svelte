<script lang="ts">
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import EventMark from './EventMark.svelte';
	import type { ZincEventSummary } from '#lib/api.js';
	import { eventKindLabel, eventStatusLabel } from '#lib/zinc-events.js';

	let { events }: { events: ZincEventSummary[] } = $props();
</script>

<TableFrame appearance="data">
	<Table.Root aria-label="Events">
		<Table.Header>
			<Table.Row>
				<Table.Head class="w-full">Event</Table.Head>
				<Table.Head class="text-right">Start</Table.Head>
				<Table.Head class="text-right">Finish</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each events as event (event.id)}
				<Table.Row>
					<Table.Cell class="max-w-0 py-3 whitespace-normal">
						<div class="flex min-w-0 items-center gap-3">
							<EventMark kind={event.kind} compact />
							<div
								class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-1"
							>
								<a
									href="/zinc/events/{event.id}"
									class="min-w-0 break-words font-semibold text-foreground hover:underline"
								>
									<span class="sr-only">
										{eventKindLabel(event.kind)}:
									</span>{event.title}
								</a>
								<span class="font-mono text-xs text-muted-foreground">
									#{event.id}
								</span>
								<Badge
									variant="outline"
									class={event.status === 'active'
										? 'border-emerald-600/40 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400'
										: 'text-muted-foreground'}
								>
									{eventStatusLabel(event.status)}
								</Badge>
							</div>
						</div>
					</Table.Cell>
					<Table.Cell
						class="py-3 text-right whitespace-nowrap text-muted-foreground"
					>
						<DateTime value={event.scheduled_start_at} />
					</Table.Cell>
					<Table.Cell
						class="py-3 text-right whitespace-nowrap text-muted-foreground"
					>
						{#if event.scheduled_end_at}<DateTime
								value={event.scheduled_end_at}
							/>{:else}<span aria-label="No finish time set">—</span>{/if}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</TableFrame>
