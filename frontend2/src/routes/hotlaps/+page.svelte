<script lang="ts">
	import Empty from '#lib/components/app/Empty.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
	const openEras = $derived([...data.eras].reverse().filter((era) => era.open));
	const historicalEras = $derived(
		[...data.eras].reverse().filter((era) => !era.open),
	);
</script>

<main id="main" class="w-full min-w-0 flex-1">
	<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
		<div class="space-y-2">
			<h1 class="racing-page-title">Hotlaps</h1>
			<p class="max-w-prose text-sm text-muted-foreground">
				Eras group LFS versions with compatible physics and tracks, keeping
				records fair when the game changes.
			</p>
		</div>
		<div
			class={[
				'grid min-w-0 gap-6',
				openEras.length > 0 &&
					historicalEras.length > 0 &&
					'lg:grid-cols-[minmax(0,2fr)_minmax(14rem,1fr)]',
			]}
		>
			{#if openEras.length}
				<section class="min-w-0" aria-labelledby="open-eras-title">
					<h2 id="open-eras-title" class="racing-section-title">Open eras</h2>
					<ul
						class={[
							'mt-3 grid gap-3',
							openEras.length === 1 ? 'max-w-72' : 'sm:grid-cols-2',
						]}
					>
						{#each openEras as era (era.id)}
							<li class="grid min-w-0">
								<a
									href={`/hotlaps/${encodeURIComponent(era.id)}`}
									class="group flex min-h-28 min-w-0 flex-col justify-between gap-3 border bg-card p-4 transition-colors hover:border-primary hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-ring"
								>
									<div class="min-w-0 space-y-2">
										<h3 class="racing-section-title break-words">
											{era.title}
										</h3>
										<p class="text-sm text-muted-foreground wrap-anywhere">
											Replays recorded with LFS {era.version_requirement}.
										</p>
									</div>
									<span
										class="text-sm font-semibold text-primary underline-offset-4 group-hover:underline"
									>
										View charts &amp; rankings
									</span>
								</a>
							</li>
						{/each}
					</ul>
				</section>
			{/if}
			{#if historicalEras.length}
				<section
					aria-labelledby="historical-eras-title"
					class={[
						'min-w-0',
						openEras.length > 0 &&
							'border-t pt-4 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-6',
					]}
				>
					<h2 id="historical-eras-title" class="racing-section-title">
						Historical eras
					</h2>
					<ul class="mt-2 space-y-1">
						{#each historicalEras as era (era.id)}
							<li>
								<Button
									variant="ghost"
									href={`/hotlaps/${encodeURIComponent(era.id)}`}
									class="h-auto min-h-8 w-full justify-start whitespace-normal py-1.5 text-left break-words"
								>
									{era.title}
								</Button>
							</li>
						{/each}
					</ul>
				</section>
			{/if}
		</div>
		{#if !data.eras.length}<Empty title="No hotlap eras available" />{/if}
	</div>
</main>
