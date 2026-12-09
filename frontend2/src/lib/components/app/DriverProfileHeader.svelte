<script lang="ts">
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import DriverLinks from '#lib/components/app/DriverLinks.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import Flag from '#lib/components/app/Flag.svelte';
	import CompareButton from '#lib/components/app/CompareButton.svelte';
	import PlayerBadge from '#lib/components/app/PlayerBadge.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useSession } from '#lib/session.svelte.js';
	import Pencil from '@lucide/svelte/icons/pencil';

	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import type { PlayerResponse } from '#lib/api.js';
	let {
		player,
		highlights,
	}: {
		player: PlayerResponse;
		highlights: {
			label: string;
			value: string;
			variant: 'purple' | 'cyan' | 'yellow' | 'neutral';
		}[];
	} = $props();
	const showUsername = $derived(
		player.display_name.toLowerCase() !== player.lfs_username.toLowerCase(),
	);
	const session = useSession();
	const ownProfile = $derived(
		session.player?.lfs_username.toLowerCase() ===
			player.lfs_username.toLowerCase(),
	);
	const href = $derived(`/drivers/${encodeURIComponent(player.lfs_username)}`);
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
			class={[
				'profile-highlights grid min-w-0 grid-cols-2 gap-2 lg:gap-x-0',
				highlights.length > 2
					? 'lg:w-[34rem] xl:w-[48rem] xl:grid-cols-4'
					: 'lg:w-[28rem]',
			]}
		>
			{#each highlights as stat (stat.label)}
				<RecordHighlight
					title={stat.label}
					variant={stat.variant}
					class="w-auto px-8 lg:w-auto lg:px-10"
				>
					<p
						class={[
							'text-right font-bold tabular-nums',
							stat.value.length > 7
								? 'text-xl sm:text-2xl'
								: 'text-2xl sm:text-3xl',
						]}
					>
						{stat.value}
					</p>
				</RecordHighlight>
			{/each}
		</div>
	{/snippet}
</PageIdentity>
<SectionBar
	label="Driver record"
	items={[
		{ label: 'Hotlaps', href, exact: true },
		{ label: 'ZINC', href: `${href}/zinc` },
	]}
/>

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
