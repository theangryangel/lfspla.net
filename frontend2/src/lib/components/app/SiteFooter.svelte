<script lang="ts">
	import { exploreLinks } from './navigation.js';

	const groups = [
		{
			title: 'Racing',
			links: [
				{ label: 'Hotlaps', href: '/hotlaps' },
				{ label: 'Drag strip', href: '/drag' },
				{ label: 'ZINC pick-up racing', href: '/zinc' },
				{ label: 'Event calendar', href: '/events' },
			],
		},
		{ title: 'Explore', links: exploreLinks },
		{
			title: 'Community',
			links: [
				{
					label: 'Forum',
					href: 'https://www.lfs.net/forum/565-LFS-Planet-Forum',
				},
				{
					label: 'Report a problem',
					href: 'https://www.lfs.net/forum/565-LFS-Planet-Forum',
				},
			],
		},
		{
			title: 'Developers',
			links: [
				{ label: 'API docs', href: '/api/docs' },
				{ label: 'Job queue', href: '/queue' },
				{
					label: 'Get involved',
					href: 'https://github.com/theangryangel/lfspla.net/blob/main/CONTRIBUTING.md',
				},
			],
		},
	];
</script>

<footer class="border-t bg-card/50 text-sm text-muted-foreground">
	<div class="mx-auto w-full max-w-screen-2xl px-4 md:px-6">
		<div
			class="grid gap-6 py-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)] lg:gap-8 lg:py-8"
		>
			<div class="max-w-sm space-y-3">
				<p class="leading-relaxed">
					A community-built alternative to LFS World: validated hotlaps, ZINC
					pick-up racing, teams, events, and hopefully more.
				</p>
				<p class="leading-relaxed">
					Independent community project. Not affiliated with
					<a
						href="https://www.lfs.net/"
						class="hover:text-foreground hover:underline underline-offset-4"
					>
						Live for Speed
					</a>.
				</p>
			</div>
			<div class="grid grid-cols-2 gap-x-4 gap-y-6 sm:grid-cols-4">
				{#each groups as group (group.title)}
					<nav aria-label={`Footer ${group.title.toLowerCase()}`}>
						<ul class="space-y-1.5">
							{#each group.links as link (link.label)}
								<li>
									<a
										href={link.href}
										data-sveltekit-reload={link.href === '/api/docs'}
										class="hover:text-foreground hover:underline underline-offset-4"
									>
										{link.label}
									</a>
								</li>
							{/each}
						</ul>
					</nav>
				{/each}
			</div>
		</div>
	</div>
</footer>
