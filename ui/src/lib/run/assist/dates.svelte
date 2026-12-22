<script lang="ts">
	// The days for a cursor flag beside a calendar of one month. The calendar shows the day the highlighted row means,
	// so the arrows preview it, with a ring on the command's other end; a click on a day picks that day. The command
	// box keeps the focus until Down from the last row moves it into the calendar, whose keys pick a day too.
	import { untrack } from 'svelte';
	import { revealRow, withinWindow } from '$lib/shared/suggestion-menu';
	import { marked } from '$lib/selection/suggest';
	import { dayItem, type Assist, type Item } from '../assist';
	import { addDays, daysIn, longDay, shortDay } from '$lib/shared/command-dates';
	import Fact from './fact.svelte';
	import Foot from './foot.svelte';
	import Head from './head.svelte';
	import MonthGrid from './month-grid.svelte';

	/** `room` is the command line's width: narrower than the list, the list hangs from its right edge instead. */
	/** `moved`: the arrows or the pointer have moved the highlight since the last keystroke. */
	/** `onreturn` puts the focus back in the command box; `onleave` says the focus left the list for somewhere else (`to`). */
	let {
		result,
		index,
		target,
		room,
		moved = false,
		onpick,
		onhover,
		onreturn,
		onleave
	}: { result: Assist; index: number; target: string; room: number; moved?: boolean; onpick: (item: Item) => void; onhover: (index: number) => void; onreturn?: () => void; onleave?: (to: EventTarget | null) => void } = $props();

	const dates = $derived(result.dates!);
	const yesterday = $derived(addDays(dates.today, -1));
	/** The day the keys are on in the calendar: while the focus is there, it is the day drawn and said. */
	let keyed = $state<string | null>(null);
	/** The day shown: the one the keys are on, else the one the highlighted row means. */
	const preview = $derived(keyed ?? result.items[index]?.day ?? null);
	let grid = $state<ReturnType<typeof MonthGrid>>();
	/** The keys go from the rows into the calendar: onto the day already typed for this end, or yesterday when none is. */
	export const enterCalendar = () => grid?.enter(dates.typedDay ?? yesterday);
	/**
	 * Setting the last day of a range that has its first: the calendar opens on the first day's month, where the
	 * range starts, and not on yesterday's, which the first row means. Once a day is typed or the highlight moved, it
	 * follows the highlighted day.
	 */
	const opensOnStart = $derived(dates.side === 'end' && !!dates.other && !moved && !result.typed);
	/** What the highlighted row adds to its day, such as which month it starts: said under the calendar. */
	const about = $derived(keyed ? null : result.items[index]?.facts.find((fact, f) => f > 0 && !/^\d/.test(fact.text)) ?? null);

	let rowsEl = $state<HTMLElement>();
	/**
	 * The list never ends below the screen: it is no taller than the room under the command box, above an on-screen
	 * keyboard too, and its body scrolls within that. Measured again when the command box or the screen changes size.
	 */
	let acEl = $state<HTMLElement>();
	let roomBelow = $state<number | null>(null);
	$effect(() => {
		const list = acEl;
		if (!list) return;
		const fit = () => {
			const view = window.visualViewport;
			roomBelow = Math.max(160, Math.floor((view ? view.offsetTop + view.height : window.innerHeight) - list.getBoundingClientRect().top - 8));
		};
		fit();
		const box = list.offsetParent ? new ResizeObserver(fit) : null;
		if (list.offsetParent) box?.observe(list.offsetParent);
		window.addEventListener('resize', fit);
		window.visualViewport?.addEventListener('resize', fit);
		return () => {
			box?.disconnect();
			window.removeEventListener('resize', fit);
			window.visualViewport?.removeEventListener('resize', fit);
		};
	});
	// The arrows' row stays in view; a new list starts at its top.
	$effect(() => {
		void result.items;
		const at = index;
		untrack(() => (at <= 0 ? rowsEl && (rowsEl.scrollTop = 0) : revealRow(rowsEl, rowsEl?.querySelector('[role="option"].on'), '.group')));
	});
	const fragment = $derived(result.typed.toLowerCase());
	/** Esc, or Shift+Tab from the calendar's first control, goes back to the command box: other page controls sit between them. */
	function onkeydown(e: KeyboardEvent & { currentTarget: HTMLElement }) {
		if (e.key === 'Escape' || (e.key === 'Tab' && e.shiftKey && e.target === e.currentTarget.querySelector('button:not([tabindex="-1"])'))) {
			e.preventDefault();
			onreturn?.();
		}
	}
	/** The list has the focus, which it hands back to the command box if it closes under it. */
	let holding = false;
	/**
	 * The focus left the list: the keys' day is forgotten, so the next visit starts on the day drawn. The list can also
	 * close under the focus, as when the selection's cursors turn out to be integers; Chromium then says the focus
	 * left for nowhere while the list is still in the page, so whether it left is judged once the list is gone or not.
	 */
	function onfocusout(e: FocusEvent & { currentTarget: HTMLElement }) {
		if (e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget)) return;
		keyed = null;
		const [list, to] = [e.currentTarget, e.relatedTarget];
		queueMicrotask(() => {
			if (!list.isConnected) return onreturn?.();
			holding = false;
			onleave?.(to);
		});
	}
	// Where closing the list says nothing of the focus at all, the focus goes back to the command box too.
	$effect(() => () => {
		if (holding) queueMicrotask(() => (!document.activeElement || document.activeElement === document.body) && onreturn?.());
	});
</script>

<div class="ac" bind:this={acEl} class:right={room < 600} style:max-height={roomBelow === null ? undefined : `${roomBelow}px`} role="listbox" aria-label={result.title} tabindex="-1" data-testid="assist-dates" onmousedown={(e) => e.preventDefault()} {onkeydown} onfocusin={(e) => ((holding = true), e.target instanceof HTMLElement && e.target.dataset.day && (keyed = e.target.dataset.day))} {onfocusout} {@attach withinWindow}>
	<Head {result} />
	<div class="body">
		<div class="rows" bind:this={rowsEl}>
			{#each result.items as item, i (item.key)}
				{@const [a, m, b] = marked(item.label, fragment)}
				<!-- raw-button: an option in the command's autocomplete list, worked from the command box, so out of the Tab order -->
				<button role="option" tabindex="-1" aria-selected={i === index} class:on={i === index} onpointermove={() => i !== index && onhover(i)} onclick={() => onpick(item)}>
					<code class="name">{a}{#if m}<mark>{m}</mark>{/if}{b}</code>
					<span class="fact">{#if item.facts[0]}<Fact {...item.facts[0]} />{/if}</span>
				</button>
			{/each}
		</div>
		<div class="pane">
			<MonthGrid
				bind:this={grid}
				single
				zoom
				keys
				start={preview}
				end={null}
				mark={dates.other}
				markLabel={dates.side === 'start' ? 'Last day' : 'First day'}
				min={dates.side === 'end' ? dates.other : null}
				max={dates.side === 'start' ? (dates.other ?? yesterday) : yesterday}
				today={dates.today}
				count={1}
				anchor={opensOnStart ? dates.other : (preview ?? dates.other)}
				onexit={onreturn}
				onday={(day) => {
					// Picked by a key in the calendar: the focus goes back to the command first, so the list sees it return, not leave.
					onreturn?.();
					onpick(dayItem(result, day));
				}}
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
		display: flex;
		width: 540px;
		flex-direction: column;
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
		min-height: 0;
		overflow-y: auto;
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
