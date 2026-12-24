<script lang="ts">
	import { mode, ModeWatcher, toggleMode } from 'mode-watcher';
	import { page } from '$app/state';
	import { MediaQuery } from 'svelte/reactivity';
	import { setHelp, type HelpTopic } from '#lib/help.svelte.js';
	import HelpSidebar from '#lib/components/app/HelpSidebar.svelte';
	import HelpButton from '#lib/components/app/HelpButton.svelte';
	import LoadingProgress from '#lib/components/app/LoadingProgress.svelte';
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import MoonIcon from '@lucide/svelte/icons/moon';
	import SunIcon from '@lucide/svelte/icons/sun';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';

	import '../app.css';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { onMount, type Snippet } from 'svelte';

	import { setComparison } from '#lib/compare.svelte.js';
	import { setFloatingPanels } from '#lib/floating-panels.svelte.js';
	import FloatingPanelStack from '#lib/components/app/FloatingPanelStack.svelte';
	import CompareTray from '#lib/components/app/CompareTray.svelte';

	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import WebhookIcon from '@lucide/svelte/icons/webhook';
	import LogOutIcon from '@lucide/svelte/icons/log-out';
	import UserRoundIcon from '@lucide/svelte/icons/user-round';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import Flag from '#lib/components/app/Flag.svelte';
	import GlobalNavigation from '#lib/components/app/GlobalNavigation.svelte';
	import * as Tooltip from '#lib/components/ui/tooltip/index.js';
	import MobileNavigation from '#lib/components/app/MobileNavigation.svelte';
	import { accountLinks } from '#lib/components/app/navigation.js';
	import Wordmark from '#lib/components/app/Wordmark.svelte';
	import SiteFooter from '#lib/components/app/SiteFooter.svelte';
	import { setApi } from '#lib/api.js';
	import { setSession } from '#lib/session.svelte.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps & { children: Snippet } = $props();

	const help = setHelp();
	const wide = new MediaQuery('(min-width: 1280px)');
	const helpTopic = $derived<HelpTopic | null>(
		page.route.id?.startsWith('/teams')
			? 'teams'
			: page.route.id === '/hotlaps' ||
				  page.route.id?.startsWith('/hotlaps/[era]')
				? 'hotlaps'
				: null,
	);
	$effect(() => {
		if (!helpTopic) help.open = false;
	});

	const comparison = setComparison();
	setFloatingPanels();
	onMount(() => {
		comparison.restore();
		window.addEventListener('storage', comparison.storage);
		return () => window.removeEventListener('storage', comparison.storage);
	});

	const api = setApi();
	const session = setSession(() => data.me, api);

	const liveEvent = $derived(data.zincLiveEvent);
	const onLiveEventPage = $derived(
		liveEvent !== null &&
			page.url.pathname === `/zinc/events/${encodeURIComponent(liveEvent.id)}`,
	);

	const pageTitle = $derived(
		page.status === 404
			? 'Page not found'
			: page.status >= 400
				? 'Something went wrong'
				: (page.data.title ?? 'Home'),
	);

	const accountIcons = {
		'/account/hotlaps': TimerIcon,
		'/account/personal': SettingsIcon,
		'/account/tokens': KeyRoundIcon,
		'/account/webhooks': WebhookIcon,
	};

	onMount(() => {
		const refresh = () => {
			if (document.visibilityState === 'visible') void session.refresh();
		};
		const timer = window.setInterval(refresh, 5 * 60 * 1000);
		document.addEventListener('visibilitychange', refresh);
		return () => {
			window.clearInterval(timer);
			document.removeEventListener('visibilitychange', refresh);
		};
	});
</script>

<svelte:head>
	<title>{pageTitle} | lfspla.net</title>
</svelte:head>

<LoadingProgress />
<ModeWatcher />

<Tooltip.Provider delayDuration={300}>
	<div
		class="flex min-h-screen min-w-0 flex-col {help.open && helpTopic
			? 'xl:pr-88'
			: ''}"
		inert={help.open && helpTopic !== null && !wide.current}
		data-sveltekit-preload-data="false"
	>
		<a class="sr-only focus:not-sr-only focus:p-4" href="#main">
			Skip to content
		</a>
		{#if session.me.site_notice}
			<aside
				aria-label="Site notice"
				class="bg-primary text-primary-foreground"
			>
				<div
					class="mx-auto flex max-w-screen-2xl items-start gap-3 px-4 py-3 text-sm md:px-6"
				>
					<TriangleAlertIcon
						class="mt-0.5 size-4 shrink-0"
						aria-hidden="true"
					/>
					<p>
						{session.me.site_notice}
					</p>
				</div>
			</aside>
		{/if}
		<header class="dark border-b bg-[oklch(0.145_0_0)] text-foreground">
			<div
				class="relative mx-auto flex min-h-16 max-w-screen-2xl items-center px-4 md:px-6"
			>
				<a class="shrink-0 text-xl" href="/">
					<Wordmark />
				</a>
				<div class="ml-6 hidden md:block">
					<GlobalNavigation eras={data.eras} />
				</div>
				<div class="ml-auto flex h-16 items-center gap-4">
					<!-- Only on pages with help, which the topic above decides. -->
					{#if helpTopic}<HelpButton topic={helpTopic} />{/if}
					<Button
						variant="outline"
						size="icon"
						onclick={toggleMode}
						aria-label="Toggle theme"
					>
						{#if mode.current === 'dark'}
							<MoonIcon class="size-4" aria-hidden="true" />
						{:else}
							<SunIcon class="size-4" aria-hidden="true" />
						{/if}
					</Button>
					<MobileNavigation eras={data.eras} />
					{#if session.signedIn}
						<div class="hidden sm:block">
							<DropdownMenu.Root>
								<DropdownMenu.Trigger>
									{#snippet child({ props })}
										<Button
											{...props}
											variant="outline"
											size="icon"
											class="!cursor-pointer sm:h-8 sm:w-auto sm:gap-1.5 sm:px-2.5"
											disabled={session.pending}
											aria-label={`Account: ${session.displayName}`}
										>
											<UserRoundIcon
												class="size-4 sm:hidden"
												aria-hidden="true"
											/>
											<Flag
												class="hidden sm:inline-flex"
												code={session.player?.flag_code}
												fallback={session.player?.country_code}
											/>
											<span class="hidden max-w-40 truncate sm:inline">
												{session.pending
													? 'Signing out...'
													: session.displayName}
											</span>
											<ChevronDownIcon
												class="hidden size-4 sm:inline"
												aria-hidden="true"
											/>
										</Button>
									{/snippet}
								</DropdownMenu.Trigger>
								<DropdownMenu.Content
									align="end"
									sideOffset={6}
									class="dark w-60 max-w-[calc(100vw-2rem)] border border-white/15 bg-[#111113] shadow-2xl ring-0"
								>
									{#each accountLinks as link (link.href)}
										{@const Icon = accountIcons[link.href]}
										<DropdownMenu.Item>
											{#snippet child({ props })}<a {...props} href={link.href}>
													<Icon
														class="size-4 text-muted-foreground"
														aria-hidden="true"
													/>{link.label}
												</a>{/snippet}
										</DropdownMenu.Item>
									{/each}
									<DropdownMenu.Separator />
									<DropdownMenu.Item
										disabled={session.pending}
										onSelect={session.signOut}
									>
										<LogOutIcon
											class="size-4 text-muted-foreground"
											aria-hidden="true"
										/>Sign out
									</DropdownMenu.Item>
								</DropdownMenu.Content>
							</DropdownMenu.Root>
						</div>
					{:else}
						<Button class="hidden sm:inline-flex" onclick={session.signIn}>
							Sign in with LFS
						</Button>
					{/if}
				</div>
			</div>
		</header>
		{#if liveEvent}
			<aside
				aria-label="Live ZINC special event"
				class="dark border-b border-time-pb/35 bg-zinc-950 text-white"
			>
				<div
					class="mx-auto flex max-w-screen-2xl flex-wrap items-center justify-between gap-3 px-4 py-2.5 text-sm md:px-6"
				>
					<div class="flex min-w-0 items-center gap-2.5">
						<Badge class="border-time-pb/30 bg-time-pb/15 text-time-pb">
							<span
								class="size-2 animate-pulse rounded-full bg-time-pb"
								aria-hidden="true"
							></span>
							Live event
						</Badge>
						<p class="truncate">
							<strong class="font-semibold text-white">{liveEvent.name}</strong>
							{#if liveEvent.details.format === 'endurance'}
								<span class="text-white/75">
									- {liveEvent.details.circuit.name} ({liveEvent.details.hours}h)
								</span>
							{/if}
						</p>
					</div>
					{#if !onLiveEventPage}
						<a
							href="/zinc/events/{encodeURIComponent(liveEvent.id)}"
							class="inline-flex shrink-0 items-center gap-1 font-medium text-brand-yellow underline-offset-4 hover:underline"
						>
							View live standings
							<ArrowRightIcon class="size-3.5" aria-hidden="true" />
						</a>
					{/if}
				</div>
			</aside>
		{/if}
		{#if session.error}
			<p
				role="alert"
				class="mx-auto w-full max-w-screen-2xl p-4 text-destructive"
			>
				{session.error}
			</p>
		{/if}
		{@render children()}
		<SiteFooter />
		<CompareTray />
		<FloatingPanelStack />
	</div>
	<HelpSidebar topic={helpTopic} modal={!wide.current} />
</Tooltip.Provider>
