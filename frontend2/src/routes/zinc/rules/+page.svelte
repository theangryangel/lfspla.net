<script lang="ts">
	import FlagIcon from '@lucide/svelte/icons/flag';
	import MessageSquareIcon from '@lucide/svelte/icons/message-square';
	import ScaleIcon from '@lucide/svelte/icons/scale';
	import ShieldAlertIcon from '@lucide/svelte/icons/shield-alert';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
</script>

<svelte:head><title>Rules | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="Rules - ZINC" />
	<ZincSeriesBar />

	<div class="mx-auto w-full max-w-screen-2xl space-y-8 p-4 md:p-6">
		<section class="max-w-3xl space-y-2">
			<h2 class="racing-section-title">Rules &amp; Code of Conduct</h2>
			<p class="text-sm leading-relaxed text-foreground/85">
				ZINC is built for clean, competitive public racing. Mistakes happen —
				deliberate wrecking, retaliation, and bad-faith driving do not belong on
				the server.
			</p>
			<p class="text-sm leading-relaxed text-muted-foreground">
				For how automated Safety Rating and incident caps work, see{' '}
				<a
					href="/zinc/about"
					class="font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
				>
					About ZINC
				</a>
				.
			</p>
		</section>

		<div class="grid gap-6 lg:grid-cols-2">
			<section
				aria-labelledby="rules-racing-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div
					class="flex items-center gap-2 text-amber-700 dark:text-brand-yellow"
				>
					<FlagIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="rules-racing-heading"
						class="racing-section-title text-foreground"
					>
						On-track standards
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Race clean and leave space:</strong>
						Avoid dive-bombing from far back, pushing cars off the circuit, or
						squeezing drivers who already have overlap.
					</li>
					<li>
						<strong class="text-foreground">No blocking or weaving:</strong>
						One defensive move on a straight is fine; reacting repeatedly to
						block a faster car behind is not.
					</li>
					<li>
						<strong class="text-foreground">No retaliation:</strong>
						If someone hits you, do not brake-check, ram, or wait for them. Two
						wrongs put both drivers at risk of penalties.
					</li>
					<li>
						<strong class="text-foreground">Rejoin safely:</strong>
						After an off or spin, hold your brakes and wait until traffic is
						clear before rejoining off the racing line.
					</li>
					<li>
						<strong class="text-foreground">Respect flags:</strong>
						Slow and stay alert under yellow flags. Under blue flags —
						especially in multiclass races — stay predictable and let lapping or
						faster-class cars through cleanly.
					</li>
				</ul>
			</section>

			<section
				aria-labelledby="rules-fairplay-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div class="flex items-center gap-2 text-sky-700 dark:text-sky-400">
					<ScaleIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="rules-fairplay-heading"
						class="racing-section-title text-foreground"
					>
						Fair play &amp; integrity
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Keep it on the track:</strong>
						Repeatedly cutting corners or abusing run-off areas to gain time is
						not allowed.
					</li>
					<li>
						<strong class="text-foreground">No farming or collusion:</strong>
						Do not stage races, swap positions, or manipulate results to farm
						points or Safety Rating.
					</li>
					<li>
						<strong class="text-foreground">No exploits:</strong>
						Do not abuse game bugs, pit-lane quirks, or incident-detection edge
						cases for an advantage.
					</li>
					<li>
						<strong class="text-foreground">One account per driver:</strong>
						Using alternate accounts to bypass Safety Rating requirements,
						penalties, or bans is prohibited.
					</li>
				</ul>
			</section>

			<section
				aria-labelledby="rules-chat-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div
					class="flex items-center gap-2 text-emerald-700 dark:text-emerald-400"
				>
					<MessageSquareIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="rules-chat-heading"
						class="racing-section-title text-foreground"
					>
						Chat &amp; sportsmanship
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Keep chat civil:</strong>
						No personal attacks, harassment, hate speech, or spam in server
						chat.
					</li>
					<li>
						<strong class="text-foreground">
							Don't argue mid-race:
						</strong>
						A quick apology goes a long way; save disputes for after the
						chequered flag instead of typing while driving.
					</li>
					<li>
						<strong class="text-foreground">Reporting incidents:</strong>
						If someone is deliberately wrecking or breaking rules, save the
						replay and report it on the{' '}
						<a
							href="https://www.lfs.net/forum/565-LFS-Planet-Forum"
							target="_blank"
							rel="noopener noreferrer"
							class="font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
						>
							LFS Planet forum
						</a>
						.
					</li>
				</ul>
			</section>

			<section
				aria-labelledby="rules-enforcement-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div class="flex items-center gap-2 text-rose-700 dark:text-rose-400">
					<ShieldAlertIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="rules-enforcement-heading"
						class="racing-section-title text-foreground"
					>
						Enforcement
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Automated systems first:</strong>
						Ordinary racing incidents are handled automatically through Safety
						Rating and per-race incident caps.
					</li>
					<li>
						<strong class="text-foreground">Steward &amp; admin action:</strong>
						Deliberate misconduct, harassment, or repeated rule-breaking may
						result in kicks, points or Safety Rating adjustments, or temporary
						and permanent bans.
					</li>
				</ul>
			</section>
		</div>
	</div>
</main>
