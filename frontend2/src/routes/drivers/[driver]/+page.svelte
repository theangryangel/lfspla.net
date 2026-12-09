<script lang="ts">
	import DriverProfileHeader from '#lib/components/app/DriverProfileHeader.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import PlayerBadge from '#lib/components/app/PlayerBadge.svelte';
	import HotlapActivity from '#lib/components/app/HotlapActivity.svelte';
	import FactList from '#lib/components/app/FactList.svelte';
	import { dateTime } from '#lib/format.js';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
	const player = $derived(data.player);
	const split =
		'grid min-w-0 items-start gap-x-8 gap-y-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]';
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
	]);
</script>

<DriverProfileHeader {player} {highlights} />
<main
	id="main"
	class="mx-auto w-full min-w-0 max-w-screen-2xl flex-1 p-4 md:p-6"
>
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
</main>
