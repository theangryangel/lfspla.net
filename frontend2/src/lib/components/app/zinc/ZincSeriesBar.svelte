<script lang="ts">
	import { page } from '$app/state';
	import SectionBar from '#lib/components/app/SectionBar.svelte';

	const items = $derived([
		{
			label: 'Venues',
			href: '/zinc/combos',
			current:
				page.url.pathname === '/zinc/combos' ||
				page.url.pathname.startsWith('/zinc/combos/'),
		},
		{
			label: 'Licences',
			href: '/zinc/vehicles',
			current:
				page.url.pathname === '/zinc/vehicles' ||
				page.url.pathname.startsWith('/zinc/vehicles/'),
		},
		{
			label: 'About',
			href: '/zinc/about',
			current:
				page.url.pathname === '/zinc/about' ||
				page.url.pathname.startsWith('/zinc/about/'),
		},
	]);
</script>

<SectionBar label="Series" {items} />
