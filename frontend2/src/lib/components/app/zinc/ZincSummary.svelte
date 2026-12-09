<script lang="ts">
	import FactList from '#lib/components/app/FactList.svelte';
	import type { ZincDriverResponse, ZincTotals } from '#lib/api.js';
	import { finish } from '#lib/zinc.js';
	import SafetyRating from './SafetyRating.svelte';

	/**
	 * A driver's ZINC record at a glance. Position and points are left to the
	 * profile's highlights.
	 */
	let {
		record,
		totals,
		showSafetyRating = true,
	}: {
		record: ZincDriverResponse;
		totals: ZincTotals;
		showSafetyRating?: boolean;
	} = $props();

	const incidents = $derived.by(() => {
		const counts = record.incidents;
		const parts = [
			[counts.collisions, 'contact', 'contacts'],
			[counts.object_hits, 'object hit', 'objects hit'],
			[counts.yellow_flags, 'yellow flag', 'yellow flags'],
			[counts.blue_flags, 'blue flag', 'blue flags'],
			[counts.blue_flag_yields, 'clean yield', 'clean yields'],
			[counts.penalties, 'penalty', 'penalties'],
			[counts.teleports_to_pits, 'teleport to pits', 'teleports to pits'],
		] as const;
		const named = parts
			.filter(([count]) => count > 0)
			.map(([count, one, many]) => `${count} ${count === 1 ? one : many}`);
		return named.length ? named.join(', ') : 'Clean';
	});
	const facts = $derived([
		...(showSafetyRating
			? [{ label: 'Safety rating', value: ratingValue }]
			: []),
		{ label: 'Races', value: totals.races.toLocaleString() },
		{ label: 'Wins', value: totals.wins.toLocaleString() },
		{ label: 'Podiums', value: totals.podiums.toLocaleString() },
		{ label: 'Best finish', value: finish(totals.best_finish) },
		{
			label: 'Incidents',
			value: incidents,
			title:
				"Contact counts against both drivers: LFS doesn't say whose fault it was.",
		},
	]);
</script>

{#snippet ratingValue()}<SafetyRating value={totals.safety_rating} />{/snippet}

<FactList {facts} label="ZINC record" />
