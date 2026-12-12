<script lang="ts">
	import { DateRangePicker } from 'bits-ui';
	import { parseDate, type DateValue } from '@internationalized/date';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { Button } from '#lib/components/ui/button/index.js';
	import { dateInput, dateRangeValues } from '#lib/filter-date-range.js';

	let {
		from = '',
		before = '',
		disabled,
		onApply,
	}: {
		from?: string;
		before?: string;
		disabled: boolean;
		onApply: (from: string, before: string) => Promise<unknown>;
	} = $props();
	let error = $state('');
	const initialRange = $derived({
		start: dateInput(from) ? parseDate(dateInput(from)) : undefined,
		end: dateInput(before, true)
			? parseDate(dateInput(before, true))
			: undefined,
	});
	let start = $derived<DateValue | undefined>(initialRange.start);
	let end = $derived<DateValue | undefined>(initialRange.end);

	function submit(event: SubmitEvent) {
		event.preventDefault();
		const range = dateRangeValues(
			start?.toString() ?? '',
			end?.toString() ?? '',
		);
		if (!range) {
			error = 'Choose valid dates, with the end on or after the start.';
			return;
		}
		error = '';
		void onApply(...range);
	}
	function preset(days: number | null) {
		const before = new Date();
		return onApply(
			days ? new Date(+before - days * 86_400_000).toISOString() : '',
			days ? before.toISOString() : '',
		);
	}
</script>

<div class="space-y-3">
	<div
		class="grid grid-cols-2 gap-1"
		role="group"
		aria-label="Submission date presets"
	>
		{#each [{ days: 7, label: 'Last 7 days' }, { days: 30, label: 'Last 30 days' }, { days: 365, label: 'Last year' }, { days: null, label: 'All time' }] as option}
			<Button variant="ghost" {disabled} onclick={() => preset(option.days)}>
				{option.label}
			</Button>
		{/each}
	</div>
	<form onsubmit={submit} class="space-y-3">
		<DateRangePicker.Root
			value={initialRange}
			onStartValueChange={(value) => (start = value)}
			onEndValueChange={(value) => (end = value)}
			{disabled}
			closeOnRangeSelect={false}
			weekdayFormat="short"
			weekStartsOn={1}
			calendarLabel="Submission dates"
			class="space-y-3"
		>
			<DateRangePicker.Label class="sr-only">
				Submission dates (UTC)
			</DateRangePicker.Label>
			{#each ['start', 'end'] as const as type}
				<div class="space-y-1">
					<span class="text-sm">
						{type === 'start' ? 'From' : 'Through'} (UTC)
					</span>
					<DateRangePicker.Input
						{type}
						aria-label={type === 'start' ? 'From (UTC)' : 'Through (UTC)'}
						class="flex min-h-8 items-center rounded-sm border border-input px-2 focus-within:ring-2 focus-within:ring-ring data-disabled:opacity-50"
					>
						{#snippet children({ segments })}
							{#each segments as { part, value }, index (index)}
								<DateRangePicker.Segment
									{part}
									class="rounded-sm px-0.5 text-sm tabular-nums outline-none focus:bg-accent aria-[valuetext=Empty]:text-muted-foreground"
								>
									{value}
								</DateRangePicker.Segment>
							{/each}
						{/snippet}
					</DateRangePicker.Input>
				</div>
			{/each}
			<DateRangePicker.Calendar class="w-full">
				{#snippet children({ months, weekdays })}
					<DateRangePicker.Header class="flex items-center justify-between">
						<DateRangePicker.PrevButton
							class="inline-flex size-8 items-center justify-center rounded-sm hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
							aria-label="Previous month"
						>
							<ChevronLeftIcon class="size-4" />
						</DateRangePicker.PrevButton>
						<DateRangePicker.Heading class="text-sm font-medium" />
						<DateRangePicker.NextButton
							class="inline-flex size-8 items-center justify-center rounded-sm hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
							aria-label="Next month"
						>
							<ChevronRightIcon class="size-4" />
						</DateRangePicker.NextButton>
					</DateRangePicker.Header>
					{#each months as month (month.value.toString())}
						<DateRangePicker.Grid class="w-full border-collapse text-sm">
							<DateRangePicker.GridHead>
								<DateRangePicker.GridRow>
									{#each weekdays as weekday}<DateRangePicker.HeadCell
											class="h-8 text-center text-sm font-normal text-muted-foreground"
										>
											{weekday.slice(0, 2)}
										</DateRangePicker.HeadCell>{/each}
								</DateRangePicker.GridRow>
							</DateRangePicker.GridHead>
							<DateRangePicker.GridBody>
								{#each month.weeks as week, index (index)}
									<DateRangePicker.GridRow>
										{#each week as date (date.toString())}
											<DateRangePicker.Cell
												{date}
												month={month.value}
												class="p-0 text-center"
											>
												<DateRangePicker.Day
													class="inline-flex size-8 cursor-pointer items-center justify-center rounded-sm text-sm tabular-nums outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring data-selected:bg-primary/15 data-highlighted:bg-primary/15 data-selection-start:bg-primary data-selection-start:text-primary-foreground data-selection-end:bg-primary data-selection-end:text-primary-foreground data-outside-month:text-muted-foreground data-disabled:pointer-events-none data-disabled:opacity-40"
												>
													{date.day}
												</DateRangePicker.Day>
											</DateRangePicker.Cell>
										{/each}
									</DateRangePicker.GridRow>
								{/each}
							</DateRangePicker.GridBody>
						</DateRangePicker.Grid>
					{/each}
				{/snippet}
			</DateRangePicker.Calendar>
		</DateRangePicker.Root>
		{#if error}<p role="alert" class="text-sm text-destructive">{error}</p>{/if}
		<Button type="submit" class="w-full" {disabled}>Apply dates</Button>
	</form>
</div>
