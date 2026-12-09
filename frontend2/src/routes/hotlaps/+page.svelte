<script lang="ts">
	import { useHelp } from '#lib/help.svelte.js';
	import Empty from '#lib/components/app/Empty.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { PageProps } from './$types';
	let { data }: PageProps = $props();
	const help = useHelp();
	const openEras = $derived([...data.eras].reverse().filter((era) => era.open));
	const historicalEras = $derived(
		[...data.eras].reverse().filter((era) => !era.open),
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
				<h1 class="hotlaps-title shrink-0 text-foreground">
					HOTLAPS &amp; DRAG
				</h1>
				<div class="max-w-lg md:border-l md:border-border md:pl-8">
					<p class="text-lg font-semibold md:text-xl">
						Validated lap records for Live for Speed.
					</p>
					<p
						class="mt-1 text-sm leading-relaxed text-muted-foreground md:text-base"
					>
						Eras group LFS versions with compatible physics and tracks, keeping
						records fair when the game changes.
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
										{#if era.description}
											<p class="text-sm wrap-anywhere">
												{era.description}
											</p>
										{/if}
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
		<div class="grid gap-8 border-t pt-6 md:grid-cols-2">
			<section
				aria-labelledby="what-is-hotlapping"
				class="max-w-prose space-y-3"
			>
				<h2 id="what-is-hotlapping" class="racing-section-title">
					What is hotlapping?
				</h2>
				<p class="text-sm leading-relaxed text-muted-foreground">
					Hotlapping is a race against the clock. Drive a clean lap on your own
					in Live for Speed, then see how your best time compares with other
					drivers on the same track and vehicle combination.
				</p>
				<p class="text-sm leading-relaxed text-muted-foreground">
					Upload your single player replay (.spr) for validation. Accepted
					personal bests appear on the charts and contribute to eligible
					rankings. You can also submit drag runs.
				</p>
			</section>
			<section aria-labelledby="first-hotlap" class="max-w-prose space-y-3">
				<h2 id="first-hotlap" class="racing-section-title">
					Set your first time
				</h2>
				<ol
					class="list-decimal space-y-2 pl-5 text-sm leading-relaxed text-muted-foreground marker:font-semibold marker:text-foreground"
				>
					<li>
						Choose an open era above and check its accepted LFS versions.
						Historical eras preserve older records.
					</li>
					<li>
						Pick a track and vehicle from the charts, record a valid run in LFS,
						and save the .spr replay.
					</li>
					<li>
						Sign in with the LFS account that recorded the run, upload your
						replay, and follow its validation in My submissions.
					</li>
				</ol>
				<Button
					variant="outline"
					size="sm"
					data-help-trigger
					aria-expanded={help.open}
					aria-controls="page-help"
					onclick={(event) => help.toggle(event.currentTarget)}
				>
					How to submit a replay
				</Button>
			</section>
		</div>
	</div>
</main>

<style>
	.hotlaps-title {
		font-family: var(--font-heading);
		font-size: clamp(3rem, 7vw, 5.25rem);
		font-weight: 700;
		font-style: italic;
		line-height: 0.85;
		letter-spacing: -0.035em;
	}
</style>
