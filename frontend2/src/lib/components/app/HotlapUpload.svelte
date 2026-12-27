<script lang="ts">
	import { LfsplanetApiError } from '@lfsplanet/sdk';
	import {
		apiErrorMessage,
		apiErrorBody,
		apiErrorRetryable,
		type EraSummary,
		type Hotlap,
		useApi,
	} from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { fileSize } from '#lib/format.js';

	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import CircleCheckBigIcon from '@lucide/svelte/icons/circle-check-big';
	import LoaderCircleIcon from '@lucide/svelte/icons/loader-circle';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import XIcon from '@lucide/svelte/icons/x';
	import { beforeNavigate, invalidate } from '$app/navigation';

	import { readSprHeader } from '#lib/spr.js';
	import { useSession } from '#lib/session.svelte.js';

	const api = useApi();

	let {
		era,
		eras,
	}: {
		era: EraSummary;
		eras?: EraSummary[];
	} = $props();

	const CONCURRENCY = 2;

	type Status = 'queued' | 'uploading' | 'redirected' | 'failed';

	interface Item {
		id: number;
		file: File;
		status: Status;
		error: string | null;
		retryable: boolean;
		elsewhere: { id: string; title: string } | null;
		eraId: string | null;
		hotlap: Hotlap | null;
	}

	const session = useSession();
	const maxBytes = $derived(session.me.max_spr_upload_bytes);

	let items = $state<Item[]>([]);
	let running = $state(false);
	let refreshError = $state('');
	let dragging = $state(false);
	let duplicates = $state(0);
	let fileInput = $state<HTMLInputElement | null>(null);
	let nextId = 1;
	// Child dragleave events also reach the dropzone.
	let dragDepth = 0;

	beforeNavigate((navigation) => {
		if (navigation.shallow && navigation.type === 'goto') return;
		if (!running) return;
		if (
			!navigation.willUnload &&
			navigation.from?.url.pathname === navigation.to?.url.pathname
		)
			return;
		if (navigation.type === 'leave') {
			navigation.cancel();
		} else if (
			!window.confirm('Uploads are still in progress. Leave this page?')
		) {
			navigation.cancel();
		}
	});

	const retryable = $derived(
		items.filter((item) => item.status === 'failed' && item.retryable).length,
	);
	const dismissible = $derived(
		items.filter(
			(item) => item.status === 'failed' || item.status === 'redirected',
		).length,
	);
	const openEra = $derived(
		(eras ?? []).findLast((candidate) => candidate.open) ?? null,
	);
	const canUpload = $derived(
		era.open && session.signedIn && session.me.allow_uploads,
	);
	const eraTitle = (id: string) =>
		(eras ?? [era]).find((candidate) => candidate.id === id)?.title ?? id;
	const key = (file: File) =>
		`${file.name}\0${file.size}\0${file.lastModified}`;

	function reject(file: File): string | null {
		if (!file.name.toLowerCase().endsWith('.spr'))
			return 'Only .spr replay files are accepted.';
		if (file.size === 0) return 'This file is empty.';
		if (file.size > maxBytes)
			return `This file is over the ${fileSize(maxBytes)} upload limit.`;
		return null;
	}

	async function add(files: FileList | null | undefined) {
		const selected = Array.from(files ?? []);
		if (!selected.length) return;
		const known = new Set(items.map((item) => key(item.file)));
		let repeated = 0;

		for (const file of selected) {
			if (known.has(key(file))) {
				repeated += 1;
				continue;
			}
			known.add(key(file));
			let error = reject(file);
			let validHeader = false;
			if (!error) {
				try {
					validHeader = (await readSprHeader(file)) !== null;
				} catch {
					error = 'This file could not be read. Please select it again.';
				}
			}
			items.push({
				id: nextId++,
				file,
				status: error || !validHeader ? 'failed' : 'queued',
				error:
					error ?? (validHeader ? null : 'This file is not an LFS replay.'),
				retryable: false,
				elsewhere: null,
				eraId: null,
				hotlap: null,
			});
		}
		duplicates = repeated;
		void pump();
	}

	function elsewhere(
		failure: LfsplanetApiError,
	): { id: string; title: string } | null {
		if (apiErrorBody(failure)?.code !== 'wrong_era') return null;
		const details = apiErrorBody(failure)?.details as
			{ era_id?: string; era_title?: string } | undefined;
		if (!details?.era_id) return null;
		return { id: details.era_id, title: details.era_title ?? details.era_id };
	}

	async function uploadOne(item: Item): Promise<boolean> {
		item.status = 'uploading';
		item.error = null;
		item.retryable = false;
		item.elsewhere = null;

		try {
			const hotlap = await api.hotlaps.uploadHotlap({
				'X-CSRF-Token': session.me.csrf_token,
				era: item.eraId ?? era.id,
				spr: item.file,
			});
			item.hotlap = hotlap;
			if (hotlap.era_id !== era.id) {
				item.status = 'redirected';
				return false;
			}
			items = items.filter((other) => other.id !== item.id);
			return true;
		} catch (failure) {
			item.status = 'failed';
			item.error =
				failure instanceof LfsplanetApiError
					? apiErrorMessage(failure)
					: 'The replay could not be uploaded.';
			item.retryable = apiErrorRetryable(failure);
			item.elsewhere =
				failure instanceof LfsplanetApiError ? elsewhere(failure) : null;
			return false;
		}
	}

	async function pump() {
		if (running || !session.me.allow_uploads) return;
		if (!items.some((item) => item.status === 'queued')) return;

		running = true;
		refreshError = '';
		let needsRefresh = false;

		const worker = async () => {
			for (;;) {
				const next = items.find((item) => item.status === 'queued');
				if (!next) return;
				const acceptedHere = await uploadOne(next);
				if (acceptedHere) needsRefresh = true;
			}
		};

		try {
			await Promise.all(Array.from({ length: CONCURRENCY }, worker));
		} finally {
			running = false;
		}

		if (needsRefresh) {
			try {
				await invalidate('app:hotlaps');
			} catch {
				refreshError =
					'Your replays were uploaded, but the list could not refresh. Please reload.';
			}
		}

		if (items.some((item) => item.status === 'queued')) {
			void pump();
		}
	}

	function retry(ids: number[], eraId: string | null = null) {
		for (const id of ids) {
			const item = items.find((candidate) => candidate.id === id);
			if (!item) continue;
			item.status = 'queued';
			item.error = null;
			item.retryable = false;
			if (eraId) item.eraId = eraId;
		}
		void pump();
	}

	function onWindowDragEnter(event: DragEvent) {
		if (!canUpload || !event.dataTransfer?.types.includes('Files')) return;
		dragDepth += 1;
		dragging = true;
	}

	function onWindowDragOver(event: DragEvent) {
		if (!canUpload || !event.dataTransfer?.types.includes('Files')) return;
		event.preventDefault();
	}

	function onWindowDragLeave() {
		if (!dragging) return;
		dragDepth = Math.max(0, dragDepth - 1);
		dragging = dragDepth > 0;
	}

	function onWindowDrop(event: DragEvent) {
		if (!canUpload || !event.dataTransfer?.types.includes('Files')) return;
		event.preventDefault();
		dragDepth = 0;
		dragging = false;
		void add(event.dataTransfer.files);
	}
</script>

<svelte:window
	ondragenter={onWindowDragEnter}
	ondragover={onWindowDragOver}
	ondragleave={onWindowDragLeave}
	ondrop={onWindowDrop}
/>

{#if session.signedIn && !era.open}
	<p class="mb-6 border-y bg-muted/20 px-4 py-3 text-sm text-muted-foreground">
		{era.title} is closed for new uploads.{#if openEra}
			Upload to
			<a
				href={`/hotlaps/${encodeURIComponent(openEra.id)}/submissions`}
				class="text-primary underline underline-offset-4"
			>
				{openEra.title}
			</a>
			instead.{/if}
	</p>
{:else if era.open && session.signedIn}
	<section class="mb-6 space-y-3" aria-label="Upload replays">
		{#if refreshError}
			<p role="alert" class="text-sm text-destructive">{refreshError}</p>
		{/if}

		{#if !session.me.allow_uploads}
			<div
				role="alert"
				class="flex items-start gap-3 border-y border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive"
			>
				<CircleAlertIcon class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
				<p class="font-medium">Hotlap uploads are currently unavailable.</p>
			</div>
		{:else}
			<div
				class="flex flex-wrap items-center justify-between gap-4 border-y px-4 py-3 transition-colors {dragging
					? 'border-primary bg-primary/10'
					: 'bg-muted/20'}"
			>
				<div class="flex min-w-0 items-center gap-3">
					<UploadIcon
						class="size-4 shrink-0 {dragging
							? 'text-primary'
							: 'text-muted-foreground'}"
						aria-hidden="true"
					/>
					<div class="min-w-0">
						<p class="text-sm font-medium">
							{dragging
								? `Drop anywhere to upload to ${era.title}`
								: 'Drop .spr replays anywhere on this page to upload'}
						</p>
						<p class="text-sm text-muted-foreground">
							LFS {era.version_requirement} - up to {fileSize(maxBytes)} each -
							<a
								href={`/hotlaps/${encodeURIComponent(era.id)}/charts`}
								class="text-primary underline underline-offset-4"
							>
								eligible combinations
							</a>
						</p>
					</div>
				</div>
				<Button type="button" size="sm" onclick={() => fileInput?.click()}>
					<UploadIcon aria-hidden="true" />
					Choose files
				</Button>
				<input
					bind:this={fileInput}
					id="spr-files"
					type="file"
					accept=".spr,application/octet-stream"
					multiple
					class="sr-only"
					onchange={(e) => {
						void add(e.currentTarget.files);
						e.currentTarget.value = '';
					}}
				/>
			</div>

			{#if duplicates}
				<p class="text-sm text-muted-foreground" role="status">
					{duplicates}
					{duplicates === 1 ? 'file was' : 'files were'} already in the upload list.
				</p>
			{/if}

			{#if items.length}
				<div class="border-y bg-card">
					<ul class="divide-y" aria-label="Active uploads">
						{#each items as item (item.id)}
							<li class="flex items-start gap-3 px-4 py-2.5">
								<span class="mt-0.5 shrink-0 text-muted-foreground">
									{#if item.status === 'uploading' || item.status === 'queued'}
										<LoaderCircleIcon class="size-4 animate-spin" />
									{:else if item.status === 'redirected'}
										<CircleCheckBigIcon class="size-4 text-time-pb" />
									{:else}
										<CircleAlertIcon class="size-4 text-destructive" />
									{/if}
								</span>
								<div class="min-w-0 flex-1">
									<p
										class="truncate text-sm font-medium"
										title={item.file.name}
									>
										{item.file.name}
									</p>
									<p class="mt-0.5 text-sm text-muted-foreground">
										{#if item.status === 'uploading'}
											Uploading {fileSize(item.file.size)}...
										{:else if item.status === 'queued'}
											Waiting to upload ({fileSize(item.file.size)})...
										{:else if item.status === 'redirected' && item.hotlap}
											Uploaded to
											<a
												href={`/hotlaps/${encodeURIComponent(item.hotlap.era_id)}/submissions`}
												class="text-primary underline underline-offset-4"
											>
												{eraTitle(item.hotlap.era_id)} submissions
											</a>.
										{:else if item.status === 'failed'}
											<span class="font-medium text-destructive">
												{item.error}
											</span>
										{/if}
									</p>
								</div>
								<div class="flex shrink-0 items-center gap-1">
									{#if item.status === 'failed' && item.elsewhere}
										<Button
											variant="outline"
											size="sm"
											disabled={running}
											onclick={() => retry([item.id], item.elsewhere?.id)}
										>
											Upload to {item.elsewhere.title}
										</Button>
									{:else if item.status === 'failed' && item.retryable}
										<Button
											variant="outline"
											size="sm"
											disabled={running}
											onclick={() => retry([item.id])}
										>
											<RotateCcwIcon />
											Retry
										</Button>
									{/if}
									{#if item.status !== 'uploading'}
										<Button
											variant="ghost"
											size="icon-sm"
											aria-label="Dismiss {item.file.name}"
											onclick={() =>
												(items = items.filter((other) => other.id !== item.id))}
										>
											<XIcon />
										</Button>
									{/if}
								</div>
							</li>
						{/each}
					</ul>
					{#if retryable > 1 || dismissible > 1}
						<div class="flex flex-wrap justify-end gap-2 border-t px-4 py-2">
							{#if retryable > 1}
								<Button
									variant="secondary"
									size="sm"
									disabled={running}
									onclick={() =>
										retry(
											items
												.filter(
													(item) => item.status === 'failed' && item.retryable,
												)
												.map((item) => item.id),
										)}
								>
									<RotateCcwIcon />
									Retry failed
								</Button>
							{/if}
							{#if dismissible > 1}
								<Button
									variant="ghost"
									size="sm"
									onclick={() =>
										(items = items.filter(
											(item) =>
												item.status === 'queued' || item.status === 'uploading',
										))}
								>
									Clear
								</Button>
							{/if}
						</div>
					{/if}
				</div>
			{/if}
		{/if}
	</section>
{/if}
