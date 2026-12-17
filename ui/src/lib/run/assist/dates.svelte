<script lang="ts">
	// The days for a cursor flag beside a calendar of one month. The calendar shows the day the highlighted row means,
	// so the arrows preview it, with a ring on the command's other end; a click on a day picks that day. The command
	// box keeps the focus throughout.
	import { untrack } from 'svelte';
	import { revealRow, withinWindow } from '$lib/browser/menu';
	import { marked } from '$lib/selection/suggest';
	import { dayItem, type Assist, type Item } from '../assist';
	import { addDays, daysIn, longDay, shortDay } from '../dates';
	import Fact from './fact.svelte';
	import Foot from './foot.svelte';
	import Head from './head.svelte';
	import MonthGrid from './month-grid.svelte';

	/** `room` is the command line's width: narrower than the list, the list hangs from its right edge instead. */
	/** `moved`: the arrows or the pointer have moved the highlight since the last keystroke. */
	let { result, index, target, room, moved = false, onpick, onhover }: { result: Assist; index: number; target: string; room: number; moved?: boolean; onpick: (item: Item) => void; onhover: (index: number) => void } = $props();

	const dates = $derived(result.dates!);
	const yesterday = $derived(addDays(dates.today, -1));
	/** The day the highlighted row means. */
	const preview = $derived(result.items[index]?.day ?? null);
	/**
	 * Setting the last day of a range that has its first: the calendar opens on the first day's month, where the
	 * range starts, and not on yesterday's, which the first row means. Once a day is typed or the highlight moved, it
	 * follows the highlighted day.
	 */
	const opensOnStart = $derived(dates.side === 'end' && !!dates.other && !moved && !result.typed);
	/** What the highlighted row adds to its day, such as which month it starts: said under the calendar. */
	const about = $derived(result.items[index]?.facts.find((fact, f) => f > 0 && !/^\d/.test(fact.text)) ?? null);

	let rowsEl = $state<HTMLElement>();
	// The arrows' row stays in view; a new list starts at its top.
	$effect(() => {
		void result.items;
		const at = index;
		untrack(() => (at <= 0 ? rowsEl && (rowsEl.scrollTop = 0) : revealRow(rowsEl, rowsEl?.querySelector('[role="option"].on'), '.group')));
	});
	const fragment = $derived(result.typed.toLowerCase());
</script>

<div class="ac" class:right={room < 600} role="listbox" aria-label={result.title} tabindex="-1" data-testid="assist-dates" onmousedown={(e) => e.preventDefault()} {@attach withinWindow}>
	<Head {result} />
	<div class="body">
		<div class="rows" bind:this={rowsEl}>
			{#each result.items as item, i (item.key)}
				{@const [a, m, b] = marked(item.label, fragment)}
				<!-- raw-button: an option in the command's autocomplete list -->
				<button role="option" aria-selected={i === index} class:on={i === index} onpointermove={() => i !== index && onhover(i)} onclick={() => onpick(item)}>
					<code class="name">{a}{#if m}<mark>{m}</mark>{/if}{b}</code>
					<span class="fact">{#if item.facts[0]}<Fact {...item.facts[0]} />{/if}</span>
				</button>
			{/each}
		</div>
		<div class="pane">
			<MonthGrid
				single
				zoom
				start={preview}
				end={null}
				mark={dates.other}
				markLabel={dates.side === 'start' ? 'Last day' : 'First day'}
				min={dates.side === 'end' ? dates.other : null}
				max={dates.side === 'start' ? (dates.other ?? yesterday) : yesterday}
				today={dates.today}
				count={1}
				anchor={opensOnStart ? dates.other : (preview ?? dates.other)}
				onday={(day) => onpick(dayItem(result, day))}
			/>
			<p class="said" data-testid="assist-dates-said">
				{#if !preview}Click a day
				{:else if dates.other}
					{@const [first, last] = dates.side === 'start' ? [preview, dates.other] : [dates.other, preview]}
					{@const days = daysIn(first, last)}
					{first === last ? longDay(first, dates.today) : `${shortDay(first, dates.today)} – ${shortDay(last, dates.today)}`}<span class="more">{days} {days === 1 ? 'day' : 'days'}</span>
				{:else}
					{dates.side === 'start' ? 'From' : 'Up to'} {longDay(preview, dates.today)}
					{#if dates.job}<span class="more">A job run needs a {dates.side === 'start' ? 'last' : 'first'} day too</span>{/if}
				{/if}
				{#if about}<span class="about"><Fact {...about} /></span>{/if}
			</p>
		</div>
	</div>
	<Foot {result} {target} />
</div>

<style>
	.ac {
		position: absolute;
		top: 100%;
		left: 0;
		z-index: 60;
		width: 540px;
		margin-top: 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
	}
	.ac.right {
		right: -1px;
		left: auto;
		max-width: calc(100vw - 264px);
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
	}
	.rows {
		max-height: 252px;
		overflow: auto;
		padding: 4px 0;
		border-right: 1px solid var(--border);
	}
	button {
		display: flex;
		width: 100%;
		align-items: baseline;
		gap: 10px;
		padding: 5px 12px;
		text-align: left;
	}
	button.on {
		background: var(--sb-hover);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.name {
		flex: none;
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.fact {
		overflow: hidden;
		min-width: 0;
		flex: 1;
		color: var(--sb-text-faint);
		font-size: 11px;
		text-align: right;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	mark {
		border-radius: 2px;
		background: color-mix(in srgb, var(--primary) 25%, transparent);
		color: inherit;
	}
	/* As wide as the calendar and three lines tall, so no words move the list. */
	.pane {
		display: flex;
		width: min-content;
		box-sizing: content-box;
		flex-direction: column;
		gap: 8px;
		padding: 10px 14px;
	}
	.said {
		min-height: 56px;
		margin: 0;
		color: var(--foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.said span {
		color: var(--sb-text-faint);
	}
	.said .more,
	.said .about {
		display: block;
		margin-top: 2px;
		font-size: 11.5px;
	}
	/* Phones: the list takes the command box's width, and the calendar goes under it. */
	@media (max-width: 767px) {
		.ac,
		.ac.right {
			right: -1px;
			left: -1px;
			width: auto;
			max-width: none;
		}
		.body {
			grid-template-columns: minmax(0, 1fr);
		}
		.rows {
			max-height: 124px;
			border-right: 0;
			border-bottom: 1px solid var(--border);
		}
		.pane {
			margin: 0 auto;
			align-items: center;
		}
	}
	/* Touch: rows tall enough to tap. */
	@media (pointer: coarse) {
		button {
			padding-top: 9px;
			padding-bottom: 9px;
		}
	}
</style>
