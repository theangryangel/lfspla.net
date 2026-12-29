<script lang="ts">
	import HotlapSubmissions from '#lib/components/app/HotlapSubmissions.svelte';
	import HotlapUpload from '#lib/components/app/HotlapUpload.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
	<h1 class="sr-only">My drag submissions</h1>
	<HotlapUpload era={data.era} eras={data.eras} />
	<HotlapSubmissions hotlaps={data.hotlaps} showEra={false} />
</div>
