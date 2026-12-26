<script lang="ts">
	import Panel from '#lib/components/app/Panel.svelte';
</script>

<div class="racing-data max-w-2xl">
	<Panel title="Webhooks have been retired" appearance="data" surface={false}>
		<p class="text-sm text-muted-foreground">
			I’m sorry, but webhook notifications have been retired and are no longer
			available on lfspla.net. Existing webhook subscriptions and delivery
			history have been removed.
		</p>
		<p class="text-sm text-muted-foreground">
			If you were relying on webhooks and want to discuss alternatives, please
			<a
				class="text-primary underline underline-offset-4"
				href="https://www.lfs.net/forum/565-LFS-Planet-Forum"
				target="_blank"
				rel="noopener noreferrer">get in touch on the forum</a
			>.
		</p>
	</Panel>
</div>
