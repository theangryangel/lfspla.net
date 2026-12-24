<script lang="ts">
	import AlertTriangleIcon from '@lucide/svelte/icons/alert-triangle';
	import FlagIcon from '@lucide/svelte/icons/flag';
	import GavelIcon from '@lucide/svelte/icons/gavel';
	import HeartHandshakeIcon from '@lucide/svelte/icons/heart-handshake';
	import SparklesIcon from '@lucide/svelte/icons/sparkles';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import WrenchIcon from '@lucide/svelte/icons/wrench';
	import DateTime from '#lib/components/app/DateTime.svelte';
	import type { RaceMomentKind } from '#lib/api.js';

	export interface MomentItem {
		kind: RaceMomentKind;
		text: string;
		lap?: number | null;
		occurred_at?: string | null;
	}

	let { moments }: { moments: MomentItem[] } = $props();

	function momentAccent(kind: RaceMomentKind): string {
		switch (kind) {
			case 'fastest_lap':
				return 'text-purple-700 dark:text-purple-400';
			case 'contact':
				return 'text-red-700 dark:text-red-400';
			case 'yellow_flag':
				return 'text-amber-700 dark:text-amber-300';
			case 'penalty':
				return 'text-orange-700 dark:text-orange-400';
			case 'yield':
				return 'text-emerald-700 dark:text-emerald-400';
			case 'highlight':
				return 'text-amber-700 dark:text-brand-yellow';
			case 'retirement':
				return 'text-muted-foreground';
		}
	}
</script>

<ol class="space-y-2.5">
	{#each moments as moment, index (index)}
		<li class="flex items-start gap-2.5 text-sm">
			<span
				class={['mt-0.5 shrink-0', momentAccent(moment.kind)]}
				aria-hidden="true"
			>
				{#if moment.kind === 'fastest_lap'}
					<TimerIcon class="size-4" />
				{:else if moment.kind === 'contact'}
					<AlertTriangleIcon class="size-4" />
				{:else if moment.kind === 'yellow_flag'}
					<FlagIcon class="size-4" />
				{:else if moment.kind === 'penalty'}
					<GavelIcon class="size-4" />
				{:else if moment.kind === 'retirement'}
					<WrenchIcon class="size-4" />
				{:else if moment.kind === 'yield'}
					<HeartHandshakeIcon class="size-4" />
				{:else}
					<SparklesIcon class="size-4" />
				{/if}
			</span>
			<div class="min-w-0 flex-1 leading-snug text-foreground/85">
				{#if moment.lap != null}
					<span
						class="mr-1.5 inline-block rounded-xs bg-muted px-1.5 py-0.5 font-mono text-[11px] font-semibold text-foreground/80"
					>
						L{moment.lap}
					</span>
				{:else if moment.occurred_at}
					<DateTime
						value={moment.occurred_at}
						format="time"
						class="mr-1.5 inline-block rounded-xs bg-muted px-1.5 py-0.5 font-mono text-[11px] font-semibold text-foreground/80"
					/>
				{/if}
				<span>{moment.text}</span>
			</div>
		</li>
	{/each}
</ol>
