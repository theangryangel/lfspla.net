<script lang="ts">
	import { beforeNavigate } from '$app/navigation';
	import Pencil from '@lucide/svelte/icons/pencil';
	import UserPlus from '@lucide/svelte/icons/user-plus';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import { useApi } from '#lib/api.js';
	import { useSession } from '#lib/session.svelte.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import BackLink from '#lib/components/app/BackLink.svelte';
	import PageIdentity from '#lib/components/app/PageIdentity.svelte';
	import RecordHighlight from '#lib/components/app/RecordHighlight.svelte';
	import TeamTags from '#lib/components/app/TeamTags.svelte';
	import Globe from '@lucide/svelte/icons/globe';
	import { teamWebsite } from '#lib/teams.js';
	import TeamInvites from '#lib/components/app/TeamInvites.svelte';
	import ChoiceSelect from '#lib/components/app/ChoiceSelect.svelte';
	import { TeamPage } from './team.svelte.js';
	import MoreHorizontal from '@lucide/svelte/icons/ellipsis';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import Flag from '#lib/components/app/Flag.svelte';
	import Empty from '#lib/components/app/Empty.svelte';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import DataSplit from '#lib/components/app/DataSplit.svelte';
	import TeamDisciplines from '#lib/components/app/TeamDisciplines.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const session = useSession();
	const t = new TeamPage(
		() => ({ team: data.team, members: data.members }),
		useApi(),
		session,
	);
	const team = $derived(data.team);
	const website = $derived(teamWebsite(team.website_url));

	let viewedTeamId: number | undefined;
	$effect(() => {
		const id = team.id;
		if (viewedTeamId !== id) {
			viewedTeamId = id;
			t.reset();
		}
	});
	$effect(() => {
		if (!t.owner) {
			t.draft = null;
			t.inviteOpen = false;
		}
	});
	beforeNavigate((navigation) => {
		if (!t.dirty || t.pending) return;
		if (
			navigation.willUnload ||
			!window.confirm('Leave this page and discard your unsaved team changes?')
		)
			navigation.cancel();
	});
</script>

{#snippet actions()}
	<div class="flex flex-wrap items-center gap-2">
		{#if t.owner}
			<div
				class="flex flex-wrap items-center gap-2"
				aria-label="Team management"
			>
				{#if t.draft}
					<Button
						variant="outline"
						disabled={t.pending}
						onclick={() => t.cancel()}
					>
						Cancel
					</Button>
					<Button disabled={t.pending || !t.dirty} onclick={() => t.save()}>
						{t.pending ? 'Saving...' : 'Save changes'}
					</Button>
				{:else}
					<DropdownMenu.Root>
						<DropdownMenu.Trigger>
							{#snippet child({ props })}<Button
									{...props}
									variant="outline"
									disabled={t.pending}
								>
									Manage team<ChevronDown aria-hidden="true" />
								</Button>
							{/snippet}
						</DropdownMenu.Trigger>
						<DropdownMenu.Content align="end">
							<DropdownMenu.Item onSelect={() => t.edit()}>
								<Pencil aria-hidden="true" />Edit team
							</DropdownMenu.Item>
							<DropdownMenu.Item
								disabled={team.status !== 'active'}
								onSelect={() => (t.inviteOpen = true)}
							>
								<UserPlus aria-hidden="true" />Invite members
							</DropdownMenu.Item>
							<DropdownMenu.Separator />
							<DropdownMenu.Item
								disabled={!t.transferOptions.length}
								onSelect={() => t.confirm('transfer')}
							>
								Transfer ownership
							</DropdownMenu.Item>
							<DropdownMenu.Separator />
							{#if team.status === 'active'}<DropdownMenu.Item
									variant="destructive"
									onSelect={() => t.confirm('disband')}
								>
									Disband team
								</DropdownMenu.Item>
							{:else}<DropdownMenu.Item
									onSelect={() => t.confirm('reactivate')}
								>
									Reactivate team
								</DropdownMenu.Item>{/if}
						</DropdownMenu.Content>
					</DropdownMenu.Root>
				{/if}
			</div>
		{/if}
	</div>
{/snippet}

<!-- A team is a thing, not a place: its identity is a band. -->
<PageIdentity label="Team">
	<div class="space-y-2.5 py-2">
		<div class="flex min-w-0 items-center gap-3">
			<BackLink href="/teams" label="teams" />
			<h1 class="racing-page-title min-w-0 break-words">{team.name}</h1>
		</div>
		<div
			class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm text-muted-foreground"
		>
			{#if team.tag}<span class="break-all font-mono">{team.tag}</span>{/if}
			<TeamTags {team} />
		</div>
		<div class="flex flex-wrap items-center gap-2 text-sm">
			{#if website}<Button
					href={website}
					target="_blank"
					rel="noopener noreferrer"
					variant="outline"
					size="sm"
				>
					<Globe aria-hidden="true" />Team website<span class="sr-only">
						(opens in a new tab)
					</span>
				</Button>{/if}
			{@render actions()}
		</div>
	</div>
	{#snippet highlight()}
		<div class="grid min-w-0 lg:w-56">
			<RecordHighlight
				title="Members"
				variant="neutral"
				class="w-auto px-8 lg:w-auto lg:px-10"
			>
				<p class="text-right text-2xl font-bold tabular-nums sm:text-3xl">
					{team.member_count.toLocaleString()}
				</p>
			</RecordHighlight>
		</div>
	{/snippet}
</PageIdentity>
<main id="main" class="w-full min-w-0 flex-1">
	{#if t.error || t.notice || t.draft}
		<div class="mx-auto w-full max-w-screen-2xl space-y-2 px-4 pt-4 md:px-6">
			{#if t.error}<p role="alert" class="text-sm text-destructive">
					{t.error}
				</p>{/if}
			{#if t.notice}<p role="status" class="text-sm text-muted-foreground">
					{t.notice}
				</p>{/if}
			{#if t.draft}<p class="text-sm text-muted-foreground">
					Editing team details. Save your changes when you’re done.
				</p>{/if}
		</div>
	{/if}
	{#if t.draft}
		<form
			onsubmit={(event) => {
				event.preventDefault();
				void t.save();
			}}
			class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6"
		>
			<h2 class="racing-section-title">Edit team</h2>
			<fieldset
				disabled={t.pending}
				class="grid max-w-2xl gap-4 sm:grid-cols-[minmax(0,1fr)_10rem]"
			>
				<div class="space-y-2">
					<label for="team-name" class="text-sm font-medium">
						Team name
					</label><Input
						id="team-name"
						bind:value={t.draft.name}
						required
						maxlength={100}
					/>
				</div>
				<div class="space-y-2">
					<label for="team-tag" class="text-sm font-medium">
						Team tag
					</label><Input
						id="team-tag"
						bind:value={t.draft.tag}
						maxlength={32}
						placeholder="Optional"
					/>
				</div>
			</fieldset>

			<fieldset disabled={t.pending} class="max-w-2xl space-y-4">
				<div class="space-y-2">
					<label for="team-description" class="text-sm font-medium">
						Description
					</label><Textarea
						id="team-description"
						bind:value={t.draft.description}
						maxlength={5000}
						rows={6}
					/>
				</div>
				<div class="space-y-2">
					<label for="team-website" class="text-sm font-medium">
						Website
					</label><Input
						id="team-website"
						bind:value={t.draft.website_url}
						maxlength={2048}
						placeholder="https://example.com"
					/>
				</div>
				<div class="space-y-2">
					<span class="text-sm font-medium"> Disciplines </span><TeamDisciplines
						bind:value={t.draft.tags}
						disabled={t.pending}
					/>
				</div>
			</fieldset>

			<div class="flex items-start gap-3">
				<Checkbox
					id="team-applications-open"
					class="mt-0.5"
					bind:checked={t.draft.accepts_applications}
					disabled={t.pending || t.team.status === 'disbanded'}
					aria-describedby="team-applications-help"
				/>
				<div class="min-w-0 space-y-1">
					<label
						for="team-applications-open"
						class="cursor-pointer text-sm font-medium"
					>
						Open to applications
					</label>
					<p
						id="team-applications-help"
						class="text-sm leading-relaxed text-muted-foreground"
					>
						{t.team.status === 'disbanded'
							? 'Reactivate the team before opening applications.'
							: 'Show that your team welcomes enquiries. People still join through an invite link.'}
					</p>
				</div>

				<!-- Enter in a field saves, as the bar's Save button does. -->
				<button type="submit" class="sr-only" tabindex="-1">
					Save changes
				</button>
			</div>
		</form>
	{:else}
		<div class="mx-auto w-full max-w-screen-2xl p-4 md:p-6">
			<DataSplit secondaryLabelledBy="team-about">
				<section aria-labelledby="team-roster" class="space-y-3">
					<!-- The band's highlight already gives the count. -->
					<h2 id="team-roster" class="racing-section-title">Members</h2>
					{#if t.members.length}
						<TableFrame appearance="data">
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>Driver</Table.Head><Table.Head>
											Role
										</Table.Head>{#if t.ownMembership}<Table.Head class="w-12">
												<span class="sr-only">Member actions</span>
											</Table.Head>{/if}
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each t.members as member (member.player.id)}
										<Table.Row>
											<Table.Cell class="whitespace-normal py-3">
												<a
													href="/drivers/{encodeURIComponent(
														member.player.lfs_username,
													)}"
													class="group flex min-w-0 items-center gap-3 rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
												>
													{#if member.player.country_code || member.player.flag_code}<Flag
															code={member.player.flag_code}
															fallback={member.player.country_code}
														/>{/if}
													<span class="min-w-0">
														<span
															class="block break-words font-medium group-hover:underline"
														>
															{member.player.display_name}
														</span>{#if member.player.display_name !== member.player.lfs_username}<span
																class="block break-words text-muted-foreground"
															>
																{member.player.lfs_username}
															</span>{/if}
													</span>
												</a>
											</Table.Cell>
											<Table.Cell>
												{#if member.role === 'owner'}<Badge variant="outline">
														Owner
													</Badge>{:else}<span class="text-muted-foreground">
														Member
													</span>{/if}
											</Table.Cell>
											{#if t.ownMembership}<Table.Cell class="text-right">
													{#if t.owner || member.player.id === session.player?.id}
														<DropdownMenu.Root>
															<DropdownMenu.Trigger>
																{#snippet child({ props })}<Button
																		{...props}
																		variant="ghost"
																		size="icon-sm"
																		aria-label={`Actions for ${member.player.lfs_username}`}
																		disabled={t.pending || t.draft !== null}
																	>
																		<MoreHorizontal aria-hidden="true" />
																	</Button>{/snippet}
															</DropdownMenu.Trigger>
															<DropdownMenu.Content align="end">
																{#if member.player.id === session.player?.id}
																	{#if t.owner && t.ownerCount > 1}<DropdownMenu.Item
																			onSelect={() =>
																				t.confirm('demote', member)}
																		>
																			Make member
																		</DropdownMenu.Item><DropdownMenu.Separator
																		/>{/if}
																	{#if member.role === 'owner' && t.ownerCount <= 1}<DropdownMenu.Item
																			disabled
																		>
																			Make another member an owner before
																			leaving
																		</DropdownMenu.Item>
																	{:else}<DropdownMenu.Item
																			variant="destructive"
																			onSelect={() => t.confirm('leave')}
																		>
																			Leave team
																		</DropdownMenu.Item>{/if}
																{:else if t.owner}
																	{#if member.role === 'member'}<DropdownMenu.Item
																			onSelect={() =>
																				t.confirm('promote', member)}
																		>
																			Make owner
																		</DropdownMenu.Item>
																	{:else}<DropdownMenu.Item
																			onSelect={() =>
																				t.confirm('demote', member)}
																		>
																			Make member
																		</DropdownMenu.Item>{/if}

																	<DropdownMenu.Item
																		onSelect={() =>
																			t.confirm('transfer', member)}
																	>
																		Transfer ownership
																	</DropdownMenu.Item>
																	<DropdownMenu.Separator />
																	<DropdownMenu.Item
																		variant="destructive"
																		onSelect={() => t.confirm('remove', member)}
																	>
																		Remove member
																	</DropdownMenu.Item>
																{/if}
															</DropdownMenu.Content>
														</DropdownMenu.Root>
													{/if}
												</Table.Cell>{/if}
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</TableFrame>
					{:else}<Empty title="No members listed" />{/if}
				</section>
				{#snippet secondary()}
					<section class="space-y-3">
						<h2 id="team-about" class="racing-section-title">About</h2>
						{#if team.description}<p
								class="max-w-prose whitespace-pre-wrap break-words leading-relaxed text-muted-foreground"
							>
								{team.description}
							</p>{/if}
						{#if team.status === 'disbanded'}<p
								class="text-sm text-muted-foreground"
							>
								This team has disbanded.
							</p>{/if}
						{#if !team.description && team.status !== 'disbanded'}<p
								class="text-sm text-muted-foreground"
							>
								No description yet.
							</p>{/if}
					</section>
				{/snippet}
			</DataSplit>
		</div>
	{/if}
</main>

{#if t.owner}<TeamInvites teamId={team.id} bind:open={t.inviteOpen} />{/if}
<Dialog.Root
	open={t.confirmation !== null}
	onOpenChange={(open) => {
		if (!open && !t.pending) t.confirmation = null;
	}}
>
	<Dialog.Content showCloseButton={!t.pending}>
		<Dialog.Header>
			<Dialog.Title>
				{t.confirmation === 'promote'
					? 'Make owner?'
					: t.confirmation === 'demote'
						? 'Make member?'
						: t.confirmation === 'disband'
							? 'Disband team?'
							: t.confirmation === 'reactivate'
								? 'Reactivate team?'
								: t.confirmation === 'transfer'
									? 'Transfer ownership?'
									: t.confirmation === 'leave'
										? 'Leave team?'
										: 'Remove member?'}
			</Dialog.Title>
			<Dialog.Description>
				{t.confirmation === 'promote'
					? `${t.target?.player.lfs_username ?? 'This member'} will have full team management access alongside the existing owners.`
					: t.confirmation === 'demote'
						? `${t.target?.player.lfs_username ?? 'This owner'} will remain a member and lose management access. Existing invite links will be revoked.`
						: t.confirmation === 'disband'
							? 'The team page and roster will remain. Applications will close and all invite links will be revoked.'
							: t.confirmation === 'reactivate'
								? 'The team will become active again. Applications stay closed and old invite links remain revoked.'
								: t.confirmation === 'transfer'
									? 'The selected member becomes an owner. You become a member and lose management access. Existing invite links will be revoked.'
									: t.confirmation === 'leave'
										? 'You will leave this team. You will need a new invitation to rejoin.'
										: `Remove ${t.target?.player.lfs_username ?? 'this member'} from the team? They will need a new invitation to rejoin.`}
			</Dialog.Description>
		</Dialog.Header>
		{#if t.confirmation === 'transfer'}<ChoiceSelect
				label="New team owner"
				value={t.transferId}
				options={[
					{ value: '', label: 'Choose a member' },
					...t.transferOptions,
				]}
				disabled={t.pending}
				onValueChange={(value) => (t.transferId = value)}
			/>{/if}
		{#if t.confirmError}<p role="alert" class="text-sm text-destructive">
				{t.confirmError}
			</p>{/if}
		<Dialog.Footer>
			<Button
				variant="outline"
				disabled={t.pending}
				onclick={() => (t.confirmation = null)}
			>
				Cancel
			</Button>
			<Button
				variant={t.confirmation === 'reactivate' ||
				t.confirmation === 'transfer' ||
				t.confirmation === 'promote'
					? 'default'
					: 'destructive'}
				disabled={t.pending || (t.confirmation === 'transfer' && !t.transferId)}
				onclick={() => t.perform()}
			>
				{t.pending
					? 'Saving...'
					: t.confirmation === 'promote'
						? 'Make owner'
						: t.confirmation === 'demote'
							? 'Make member'
							: t.confirmation === 'disband'
								? 'Disband team'
								: t.confirmation === 'reactivate'
									? 'Reactivate team'
									: t.confirmation === 'transfer'
										? 'Transfer ownership'
										: t.confirmation === 'leave'
											? 'Leave team'
											: 'Remove member'}
			</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
