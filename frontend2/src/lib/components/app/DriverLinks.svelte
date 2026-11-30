<script lang="ts">
	import type { Snippet } from 'svelte';
	import BrandIcon from '#lib/components/app/BrandIcon.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { ProfileLinks } from '#lib/api.js';

	/** A driver's links, then `actions` (Compare, Edit profile), as one row. */
	let { links, actions }: { links: ProfileLinks; actions?: Snippet } = $props();
</script>

<div class="flex flex-wrap items-center gap-2" aria-label="Driver links">
	{#if links.twitch_channel}<Button
			href={`https://www.twitch.tv/${links.twitch_channel}`}
			target="_blank"
			rel="ugc nofollow noopener noreferrer"
			variant="outline"
			size="sm"
			class="text-purple-700 dark:text-purple-300"
		>
			<BrandIcon name="twitch" /> Twitch
		</Button>{/if}
	{#if links.youtube_channel}<Button
			href={links.youtube_channel}
			target="_blank"
			rel="ugc nofollow noopener noreferrer"
			variant="outline"
			size="sm"
			class="text-red-700 dark:text-red-300"
		>
			<BrandIcon name="youtube" /> YouTube
		</Button>{/if}
	{#if links.website_url}<Button
			href={links.website_url}
			target="_blank"
			rel="ugc nofollow noopener noreferrer"
			variant="outline"
			size="sm"
		>
			Website
		</Button>{/if}
	{@render actions?.()}
</div>
