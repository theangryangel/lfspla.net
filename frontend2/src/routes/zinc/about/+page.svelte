<script lang="ts">
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import TerminalIcon from '@lucide/svelte/icons/terminal';
	import TrophyIcon from '@lucide/svelte/icons/trophy';
	import TableFrame from '#lib/components/app/TableFrame.svelte';
	import ZincHeader from '#lib/components/app/zinc/ZincHeader.svelte';
	import ZincSeriesBar from '#lib/components/app/zinc/ZincSeriesBar.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';

	const commands = [
		{
			cmd: '!cars',
			description:
				"Opens this venue's vehicle guide with setup, tyre, and licence requirements.",
		},
		{
			cmd: '!rank',
			description:
				'Opens your personal ZINC rank card with points, SR, and next unlock.',
		},
		{
			cmd: '!top',
			description: 'Opens the live in-game ZINC leaderboard.',
		},
		{
			cmd: '!stats',
			description:
				'Alias for !rank - opens your personal ZINC stats and rank panel.',
		},
		{
			cmd: '!motd',
			description: 'Reopens the server welcome message.',
		},
		{
			cmd: '!help',
			description: 'Lists all available ZINC server commands.',
		},
	];

	const safetyModes = [
		{
			mode: 'Standard',
			badgeClass:
				'border-amber-500/40 bg-amber-500/10 text-amber-800 dark:border-brand-yellow/40 dark:bg-brand-yellow/10 dark:text-brand-yellow',
			cap: '17x (warn at 12x)',
			summary:
				'Full incident scoring for circuit racing. Light taps, heavy collisions, yellow flags, penalties, and pit teleports all count.',
		},
		{
			mode: 'Relaxed',
			badgeClass:
				'border-sky-500/40 bg-sky-500/10 text-sky-800 dark:border-sky-400/40 dark:bg-sky-400/10 dark:text-sky-200',
			cap: '25x (warn at 18x)',
			summary:
				'Used on rallycross and close-contact layouts. Light rubs are ignored and heavy contact penalties are halved.',
		},
		{
			mode: 'Suspended',
			badgeClass: 'border-border bg-muted/50 text-muted-foreground',
			cap: 'Disabled',
			summary:
				'Used for fun or novelty venues. No Safety Rating is gained or lost and the incident cap is turned off.',
		},
	];
</script>

<svelte:head><title>About | ZINC | lfspla.net</title></svelte:head>

<main id="main" class="w-full min-w-0 flex-1">
	<ZincHeader title="About ZINC" />
	<ZincSeriesBar />

	<div class="mx-auto w-full max-w-screen-2xl space-y-8 p-4 md:p-6">
		<section class="max-w-3xl space-y-2">
			<h2 class="racing-section-title">What is ZINC?</h2>
			<p class="text-sm leading-relaxed text-foreground/85">
				<strong class="font-semibold text-foreground">ZINC Is Not CTRA</strong>,
				but it's inspired by and brought to you with the experience from some of
				the CTRA team. It's a persistent multiplayer racing experience for Live
				for Speed built around points, licence progression, and clean public
				racing.
			</p>
			<p class="text-sm leading-relaxed text-muted-foreground">
				Every race you finish carries forward. Join the server whenever you
				want, compete across a rotating pool of curated{' '}
				<a
					href="/zinc/combos"
					class="font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
				>
					venues
				</a>
				, earn points and Safety Rating to progress through{' '}
				<a
					href="/zinc/vehicles"
					class="font-medium text-amber-700 underline-offset-4 hover:underline dark:text-brand-yellow"
				>
					licence grades
				</a>
				, and build a lasting personal, nation, and team career record.
			</p>
		</section>

		<div class="grid gap-6 lg:grid-cols-2">
			<section
				aria-labelledby="about-points-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div
					class="flex items-center gap-2 text-amber-700 dark:text-brand-yellow"
				>
					<TrophyIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="about-points-heading"
						class="racing-section-title text-foreground"
					>
						Points &amp; licence progression
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Participation (+1 pt):</strong> Every
						clean, confirmed race finish earns 1 point, provided you stay under the
						race incident cap and aren't disqualified.
					</li>
					<li>
						<strong class="text-foreground">
							Podium bonuses (+3 / +2 / +1):
						</strong>
						Finishing 1st, 2nd, or 3rd in a class (or overall in a single-class race)
						with at least 2 human starters awards bonus points on top of participation.
					</li>
					<li>
						<strong class="text-foreground">Permanent unlocks:</strong> Points permanently
						unlock faster machinery across ZINC's vehicle classes (from Beginner cars
						through touring and road classes up to GT2, GTR, and Prototypes). Some
						variants require added ballast, intake restrictions, or specific tyre
						compounds to keep grids close. Vehicles and venues with a minimum Safety
						Rating also require your current SR to meet that minimum each time you
						join. If it drops below the requirement, your points remain earned and
						access returns when your SR recovers.
					</li>
					<li>
						<strong class="text-foreground">Loaner cars:</strong> If you haven't unlocked
						any of the vehicles at the current venue yet, ZINC automatically grants
						loaner access to the venue's lowest-requirement car(s) (provided you meet
						any Safety Rating requirement and set the required garage restrictions
						and tyres).
					</li>
					<li>
						<strong class="text-foreground">Standings:</strong> Personal, Nation,
						and Team standings rank by total points, then wins.
					</li>
				</ul>
			</section>

			<section
				aria-labelledby="about-sr-heading"
				class="space-y-3 rounded-md border border-border bg-card p-5"
			>
				<div
					class="flex items-center gap-2 text-emerald-700 dark:text-emerald-400"
				>
					<ShieldCheckIcon class="size-4 shrink-0" aria-hidden="true" />
					<h3
						id="about-sr-heading"
						class="racing-section-title text-foreground"
					>
						Safety Rating (SR)
					</h3>
				</div>
				<ul class="space-y-2 text-sm leading-relaxed text-foreground/85">
					<li>
						<strong class="text-foreground">Scale:</strong> Runs from{' '}
						<span class="font-mono text-foreground">0.00</span> to{' '}
						<span class="font-mono text-foreground">4.99</span>. Every driver
						starts at <span class="font-mono text-foreground">2.50</span> (neutral).
					</li>
					<li>
						<strong class="text-foreground">Gaining SR:</strong> Earned from time-weighted
						clean racing, clean finishes, and cleanly yielding under blue flags. Clean
						driving earns up to +0.30 SR at +0.04 per minute, plus +0.12 for a clean
						finish, before grid-size scaling. Solo races earn 25% of the normal gain.
					</li>
					<li>
						<strong class="text-foreground">Losing SR:</strong> Severity-weighted
						car-to-car contact, yellow flags, LFS penalties, pit teleports, and retirements
						(heavier after incidents). Rapid multi-hit bursts between the same two
						cars within 2.5 seconds are merged into a single incident, and object
						hits are ignored for custom-layout compatibility.
					</li>
					<li>
						<strong class="text-foreground">Live incident cap:</strong>
						Incidents accumulate
						<span class="font-mono text-foreground">x</span>-points in chat
						during the race. Reaching the venue's cap forfeits ZINC points for
						that race.
					</li>
				</ul>
			</section>
		</div>

		<section aria-labelledby="about-modes-heading" class="space-y-3">
			<div class="space-y-1">
				<h3 id="about-modes-heading" class="racing-section-title">
					Venue safety modes
				</h3>
				<p class="max-w-2xl text-sm text-muted-foreground">
					Each venue runs under one of three safety modes so rallycross and
					novelty events aren't judged by the same strictness as circuit races.
				</p>
			</div>

			<TableFrame appearance="data">
				<Table.Root aria-label="Venue safety modes">
					<Table.Header>
						<Table.Row>
							<Table.Head class="w-36">Mode</Table.Head>
							<Table.Head class="w-44 whitespace-nowrap">
								Incident cap
							</Table.Head>
							<Table.Head>Rules</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each safetyModes as item (item.mode)}
							<Table.Row>
								<Table.Cell class="whitespace-nowrap">
									<Badge variant="outline" class={item.badgeClass}>
										{item.mode}
									</Badge>
								</Table.Cell>
								<Table.Cell class="font-mono text-xs whitespace-nowrap">
									{item.cap}
								</Table.Cell>
								<Table.Cell
									class="whitespace-normal text-sm text-foreground/85"
								>
									{item.summary}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</TableFrame>
		</section>

		<section aria-labelledby="about-commands-heading" class="space-y-3">
			<div class="flex items-center gap-2">
				<TerminalIcon
					class="size-4 text-amber-700 dark:text-brand-yellow"
					aria-hidden="true"
				/>
				<h3 id="about-commands-heading" class="racing-section-title">
					In-game commands
				</h3>
			</div>
			<TableFrame appearance="data">
				<Table.Root aria-label="In-game commands">
					<Table.Header>
						<Table.Row>
							<Table.Head class="w-36">Command</Table.Head>
							<Table.Head>Description</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each commands as item (item.cmd)}
							<Table.Row>
								<Table.Cell
									class="font-mono text-sm font-semibold text-amber-700 dark:text-brand-yellow"
								>
									{item.cmd}
								</Table.Cell>
								<Table.Cell
									class="whitespace-normal text-sm text-foreground/85"
								>
									{item.description}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</TableFrame>
		</section>
	</div>
</main>
