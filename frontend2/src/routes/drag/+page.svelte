<script lang="ts">
	import Empty from '#lib/components/app/Empty.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const dragEras = $derived(data.eras.filter((era) => era.has_drag));
	const openEras = $derived([...dragEras].reverse().filter((era) => era.open));
	const historicalEras = $derived(
		[...dragEras].reverse().filter((era) => !era.open),
	);
</script>

<main id="main" class="flex w-full min-w-0 flex-1 flex-col">
	<header
		class="relative isolate overflow-hidden border-b bg-card text-card-foreground"
	>
		<img
			src="/images/navigation/circuit.webp"
			alt=""
			class="absolute inset-0 -z-30 h-full w-full object-cover object-[70%_60%] grayscale opacity-40 dark:opacity-35"
		/>
		<div
			class="absolute inset-0 -z-20 bg-linear-to-r from-card via-card/90 to-card/20"
		></div>
		<div
			class="absolute inset-x-0 bottom-0 -z-10 h-1/3 bg-linear-to-t from-card/70 to-transparent"
		></div>
		<div class="mx-auto w-full max-w-screen-2xl px-4 py-7 md:px-6 md:py-10">
			<div class="flex flex-col gap-3 md:flex-row md:items-center md:gap-8">
				<h1 class="drag-title shrink-0 text-foreground">DRAG STRIP</h1>
				<div class="max-w-lg md:border-l md:border-border md:pl-8">
					<p class="text-lg font-semibold md:text-xl">
						Quarter-mile timeslips, strip records, and ET clubs for Live for
						Speed.
					</p>
					<p
						class="mt-1 text-sm leading-relaxed text-muted-foreground md:text-base"
					>
						Upload single-player replays for HLVC validation and compare 1/8
						mile, back-half, and 1/4 mile elapsed times across stock cars and
						mods.
					</p>
				</div>
			</div>
		</div>
	</header>

	<div class="mx-auto w-full max-w-screen-2xl space-y-6 p-4 md:p-6">
		<div
			class={[
				'grid min-w-0 gap-6',
				openEras.length > 0 &&
					historicalEras.length > 0 &&
					'lg:grid-cols-[minmax(0,2fr)_minmax(14rem,1fr)]',
			]}
		>
			{#if openEras.length}
				<section class="min-w-0" aria-labelledby="open-drag-eras-title">
					<h2 id="open-drag-eras-title" class="racing-section-title">
						Open eras
					</h2>
					<ul
						class={[
							'mt-3 grid gap-3',
							openEras.length === 1 ? 'max-w-72' : 'sm:grid-cols-2',
						]}
					>
						{#each openEras as era (era.id)}
							<li class="grid min-w-0">
								<a
									href={`/drag/${encodeURIComponent(era.id)}`}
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
										View strip records &amp; clubs
									</span>
								</a>
							</li>
						{/each}
					</ul>
				</section>
			{/if}
			{#if historicalEras.length}
				<section
					aria-labelledby="historical-drag-eras-title"
					class={[
						'min-w-0',
						openEras.length > 0 &&
							'border-t pt-4 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-6',
					]}
				>
					<h2 id="historical-drag-eras-title" class="racing-section-title">
						Historical eras
					</h2>
					<ul class="mt-2 space-y-1">
						{#each historicalEras as era (era.id)}
							<li>
								<Button
									variant="ghost"
									href={`/drag/${encodeURIComponent(era.id)}`}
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
		{#if !dragEras.length}<Empty title="No drag eras available" />{/if}
	</div>
</main>

<style>
	.drag-title {
		font-family: 'Barlow Condensed', sans-serif;
		font-size: clamp(2.5rem, 6vw, 3.75rem);
		font-weight: 800;
		font-style: italic;
		line-height: 0.9;
		letter-spacing: -0.02em;
	}
</style>
