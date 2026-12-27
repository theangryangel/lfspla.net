<script lang="ts">
	import { page } from '$app/state';

	const era = $derived(page.data.era);
	const base = $derived(
		era ? `/hotlaps/${encodeURIComponent(era.id)}` : '/hotlaps',
	);
</script>

<div class="space-y-6 text-sm">
	<p class="leading-relaxed text-muted-foreground">
		Record a clean run in Live for Speed, save the replay, then upload it here.
		Keep this guide open while you work through the steps.
	</p>
	<ol
		class="list-decimal space-y-5 pl-5 marker:font-semibold marker:text-foreground"
	>
		<li class="space-y-2 pl-1">
			<h3 class="font-semibold">Choose a chart and LFS version</h3>
			<p class="leading-relaxed text-muted-foreground">
				{#if era}
					Browse the <a href={`${base}/charts`}>charts</a> for a track and
					vehicle combination you want to drive. Your replay must match this
					era's accepted LFS versions:
					<strong class="font-medium text-foreground">
						{era.version_requirement}
					</strong>.
				{:else}
					Choose an open era from <a href="/hotlaps">Hotlaps &amp; Drag</a>,
					then browse its charts for a track and vehicle combination. Check the
					era's accepted LFS versions before recording your run. Historical eras
					preserve older records and are closed to uploads.
				{/if}
			</p>
			{#if era && !era.open}
				<p class="leading-relaxed text-muted-foreground">
					This era is closed to uploads. Choose an <a href="/hotlaps">
						open era
					</a> to submit a new time.
				</p>
			{/if}
		</li>
		<li class="space-y-2 pl-1">
			<h3 class="font-semibold">Record your run</h3>
			<p class="leading-relaxed text-muted-foreground">
				In LFS, choose Hotlapping and select your track and vehicle. Drive a
				clean run that passes LFS's hotlap validity check (HLVC), then save the
				single player replay (.spr). You'll find saved replays in your LFS
				installation's
				<code class="text-foreground">data/spr</code> folder.
			</p>
		</li>
		<li class="space-y-2 pl-1">
			<h3 class="font-semibold">Sign in and upload</h3>
			<p class="leading-relaxed text-muted-foreground">
				Sign in with the LFS account used to record your replay. Open
				{#if era}<a href={`${base}/submissions`}>
						Upload replays
					</a>{:else}<strong class="font-medium text-foreground">
						Upload replays
					</strong>{/if}
				in an open era's toolbar, then drop your .spr files anywhere on the page or
				choose files. You can upload more than one replay at a time.
			</p>
		</li>
		<li class="space-y-2 pl-1">
			<h3 class="font-semibold">Check the result</h3>
			<p class="leading-relaxed text-muted-foreground">
				Each upload is queued for HLVC validation and updates live on
				{#if era}<a href={`${base}/submissions`}>My submissions</a>{:else}My
					submissions in your chosen era{/if} once finished, showing your rank or
				why a replay wasn't accepted. Validated personal bests appear on the matching
				chart and contribute to eligible rankings.
			</p>
		</li>
	</ol>
	<section class="space-y-2 border-t pt-5">
		<h3 class="font-semibold">Working towards a rank?</h3>
		<p class="leading-relaxed text-muted-foreground">
			Open {#if era}a <a href={`${base}/rankings`}>ranking</a>{:else}a ranking
				in your chosen era{/if} and choose
			<strong class="font-medium text-foreground">
				Rank info &amp; progress
			</strong>
			for its scoring rules, combinations and your progress.
		</p>
	</section>
</div>
