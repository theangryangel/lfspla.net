<script lang="ts">
	import type { LayoutProps } from './$types';
	import { page } from '$app/state';
	import SectionBar from '#lib/components/app/SectionBar.svelte';
	import { accountLinks } from '#lib/components/app/navigation.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useSession } from '#lib/session.svelte.js';
	let { children }: LayoutProps = $props();
	const session = useSession();
	// Short labels for the bar; the full name titles the page.
	const sections = accountLinks.map(({ href, shortLabel, label, description }) => ({
		label: shortLabel,
		title: label,
		href,
		description,
	}));
	const current = $derived(
		sections.find((section) => section.href === page.url.pathname),
	);
</script>

{#snippet mark()}
	<span class="racing-section-title block">My account</span>
{/snippet}

<SectionBar label="Account" {mark} items={sections} />
<main
	id="main"
	class="mx-auto w-full min-w-0 max-w-screen-2xl flex-1 space-y-6 p-4 md:p-6"
>
	<h1 class="sr-only">{current?.title ?? 'Your account'}</h1>
	{#if current?.description}<p class="text-sm text-muted-foreground">
			{current.description}
		</p>{/if}
	{#if session.signedIn}
		{@render children()}
	{:else}
		<p class="text-sm text-muted-foreground">Sign in to manage your account.</p>
		<Button onclick={session.signIn}>Sign in with LFS</Button>
	{/if}
</main>
