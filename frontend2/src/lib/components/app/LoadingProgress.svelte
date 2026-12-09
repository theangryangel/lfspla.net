<script lang="ts">
	import { untrack } from 'svelte';
	import { navigating } from '$app/state';
	import { MediaQuery } from 'svelte/reactivity';
	import { BProgress } from '@bprogress/core';
	import { beginLoading, loading } from '#lib/loading-progress.svelte.js';

	const reducedMotion = new MediaQuery('(prefers-reduced-motion: reduce)');
	let visible = $state(false);

	$effect(() => {
		if (!navigating.to || navigating.willUnload) return;
		return beginLoading();
	});

	$effect(() => {
		BProgress.configure({
			showSpinner: false,
			trickle: !reducedMotion.current,
			speed: reducedMotion.current ? 0 : 200,
		});
	});

	$effect(() => {
		if (loading.active) {
			const timer = setTimeout(() => {
				visible = true;
				BProgress.start();
			}, 150);
			return () => clearTimeout(timer);
		}
		untrack(() => {
			if (visible) BProgress.done();
			visible = false;
		});
	});

	$effect(() => () => {
		BProgress.remove();
	});
</script>

<div role="status" class="sr-only">{visible ? 'Loading...' : ''}</div>

<style>
	:global(.bprogress) {
		--bprogress-color: var(--primary);
		--bprogress-height: 2px;
		--bprogress-box-shadow: none;
	}
</style>
