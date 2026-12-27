<script lang="ts">
	import HotlapSubmissions from '#lib/components/app/HotlapSubmissions.svelte';
	import HotlapUpload from '#lib/components/app/HotlapUpload.svelte';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
</script>

<HotlapUpload era={data.era} eras={data.eras} />
<HotlapSubmissions hotlaps={data.hotlaps} showEra={false} />
