<script lang="ts">
	import { page } from '$app/state';
	import SectionBar from '#lib/components/app/SectionBar.svelte';

	const items = $derived([
		{
			label: 'About',
			href: '/zinc/about',
			current:
				page.url.pathname === '/zinc/about' ||
				page.url.pathname.startsWith('/zinc/about/'),
		},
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
			label: 'Rules',
			href: '/zinc/rules',
			current:
				page.url.pathname === '/zinc/rules' ||
				page.url.pathname.startsWith('/zinc/rules/'),
		},
	]);
</script>

<SectionBar label="About" {items} />
