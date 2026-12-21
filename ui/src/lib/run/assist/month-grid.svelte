<script lang="ts">
	// Months of whole UTC days with a day or a range drawn on them. It keeps no dates of its own: they are the
	// caller's, so the calendar always shows what the command says. With `keys`, the keyboard moves through it.
	import { tick } from 'svelte';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { addDays, addMonths, daysIn, monthEnd, monthLabel, monthsBetween, monthShort, monthStart } from '$lib/shared/command-dates';

	let {
		start,
		end,
		soft = false,
		single = false,
		mark = null,
		markLabel = '',
		zoom = false,
		min = null,
		max,
		today,
		count = 2,
		anchor = null,
		keys = false,
		onday,
		onexit
	}: {
		start: string | null;
		end: string | null;
		/** The end isn't in the command yet: drawn as an outline. */
		soft?: boolean;
		/** One day at a time: `start` is the day drawn, and no range. */
		single?: boolean;
		/** With `single`, the range's other end: ringed, and named by `markLabel`. */
		mark?: string | null;
		markLabel?: string;
		/** The heading is a button: a click shows the year's months, and a click there shows years. One month only. */
		zoom?: boolean;
		/** The first and last day that can be picked. */
		min?: string | null;
		max: string;
		today: string;
		/** Months side by side. */
		count?: number;
		/** A day to keep in view; the range's start otherwise. */
		anchor?: string | null;
		/** The heading, the months, the years and the days take the keyboard: arrows move, Enter or Tab picks. */
		keys?: boolean;
		onday: (day: string) => void;
		/** Up from the calendar's top row, with `keys`: the focus goes back to whoever shows the calendar. */
		onexit?: () => void;
	} = $props();

	/** The first month shown: the one in view, but never so late that a shown month is all in the future. */
	const base = $derived.by(() => {
		const wanted = monthStart(anchor ?? start ?? max);
		const latest = addMonths(max, -(count - 1));
		return wanted < latest ? wanted : latest;
	});
	/** How far the arrows have moved from there; back to none when the range moves the view. */
	let moved = $state<{ base: string; by: number }>({ base: '', by: 0 });
	const by = $derived(moved.base === base ? moved.by : 0);
	const first = $derived(addMonths(base, by));
	const months = $derived(Array.from({ length: count }, (_, i) => addMonths(first, i)));
	const move = (n: number) => (moved = { base, by: by + n });

	// ---- zoomed out: a year's months, then years ----
	/** `year`: the year whose months show, or the last of the twelve years shown. Kept for the view it was opened on, so a day previewed from outside brings the days back. */
	let zoomed = $state<{ base: string; view: 'months' | 'years'; year: number }>({ base: '', view: 'months', year: 0 });
	const view = $derived(zoom && zoomed.base === base ? zoomed.view : 'days');
	const yearOf = (day: string) => Number(day.slice(0, 4));
	const maxYear = $derived(yearOf(max));
	const years = $derived(Array.from({ length: 12 }, (_, i) => zoomed.year - 11 + i));
	const yearMonths = $derived(Array.from({ length: 12 }, (_, i) => `${zoomed.year}-${String(i + 1).padStart(2, '0')}-01`));
	/** Out one step. The pages of years end on the last year with a day to pick. */
	const zoomOut = () => (zoomed = view === 'days' ? { base, view: 'months', year: yearOf(first) } : { base, view: 'years', year: maxYear - 12 * Math.floor((maxYear - zoomed.year) / 12) });
	const monthOff = (month: string) => month > max || (!!min && monthEnd(month) < min);
	const yearOff = (year: number) => year > maxYear || (!!min && year < yearOf(min));
	function pickMonth(month: string) {
		move(monthsBetween(first, month));
		zoomed = { ...zoomed, base: '' };
	}
	const pickYear = (year: number) => (zoomed = { base, view: 'months', year });
	/** The arrows step by what is shown: a month, a year, or twelve years. */
	function step(n: number) {
		if (view === 'days') move(n);
		else zoomed = { ...zoomed, year: zoomed.year + (view === 'months' ? n : 12 * n) };
	}
	const laterOff = $derived(view === 'days' ? months[count - 1] >= monthStart(max) : zoomed.year >= maxYear);
	const earlierOff = $derived(!!min && (view === 'days' ? first <= monthStart(min) : view === 'months' ? zoomed.year <= yearOf(min) : zoomed.year - 11 <= yearOf(min)));

	/** A month's days in six weeks that start on Monday, so every month is as tall; null pads the first and last weeks. */
	function cells(month: string): (string | null)[] {
		const lead = (new Date(`${month}T00:00:00Z`).getUTCDay() + 6) % 7;
		const days = [...Array.from({ length: lead }, () => null), ...Array.from({ length: daysIn(month, monthEnd(month)) }, (_, i) => addDays(month, i))];
		return [...days, ...Array.from({ length: 42 - days.length }, () => null)];
	}

	/** The range drawn; one day at a time, the day alone. */
	const drawn = $derived(single ? { from: start, to: start } : { from: start, to: end ?? start });
	const off = (day: string) => day > max || (!!min && day < min);

	// ---- keys: one day, month or year takes Tab, the arrows move from it ----
	let el = $state<HTMLElement>();
	/** The day the keys moved to, until the focus leaves the calendar or a day is picked. */
	let at = $state<string | null>(null);
	const focusDay = $derived.by(() => {
		const day = at ?? end ?? start ?? max;
		const within = day > max ? max : min && day < min ? min : day;
		if (within >= first && within <= monthEnd(months[count - 1])) return within;
		// The months in view hold none of those: their first day that can be picked.
		return min && first < min ? min : first;
	});
	/** The month and the year that take Tab: where the days were, else the first that can be picked. */
	const monthStop = $derived(yearMonths.find((m) => m === first && !monthOff(m)) ?? yearMonths.find((m) => !monthOff(m)) ?? yearMonths[0]);
	const yearStop = $derived(years.find((y) => y === yearOf(first) && !yearOff(y)) ?? years.find((y) => !yearOff(y)) ?? years[0]);
	const STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7, PageUp: -28, PageDown: 28 };
	const TILE_STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -3, ArrowDown: 3 };
	const tiles = () => [...(el?.querySelectorAll<HTMLElement>('.tile') ?? [])];
	const stopTile = () => el?.querySelector<HTMLElement>('.tile[tabindex="0"]');
	const heading = () => el?.querySelector<HTMLElement>('[data-testid=month-grid-zoom]');
	/** The tile at `i`, or the nearest one that can be picked. */
	const tileNear = (i: number) =>
		tiles()
			.map((tile, j) => ({ tile, far: Math.abs(j - i) }))
			.filter(({ tile }) => !tile.classList.contains('off'))
			.sort((a, b) => a.far - b.far)[0]?.tile;
	/**
	 * Redraws with the focus held on the calendar itself, then puts it on what `find` gives. A focused button that is
	 * redrawn drops the focus, and whoever shows the calendar would take that for the focus leaving.
	 */
	async function refocus(change: () => void, find: () => HTMLElement | null | undefined) {
		el?.focus();
		change();
		await tick();
		(find() ?? el)?.focus();
	}
	/** An earlier or later year of months, or twelve years; nothing where the arrow for it is greyed out. */
	async function page(n: number, i: number) {
		if (n < 0 ? earlierOff : laterOff) return;
		await refocus(
			() => step(n),
			() => tileNear(i)
		);
	}
	/** Up from the top row: to the heading, or out of the calendar where there is none, as over the years. */
	function up() {
		const top = heading();
		if (top) top.focus();
		else onexit?.();
	}
	/** Puts the focus on `day`, with its month brought into view. */
	const focusOn = (day: string) =>
		refocus(
			() => {
				at = day;
				if (day < first) move(monthsBetween(first, day));
				else if (day > monthEnd(months[count - 1])) move(monthsBetween(months[count - 1], day));
			},
			() => el?.querySelector<HTMLElement>(`[data-day="${day}"]`)
		);
	/**
	 * The focus comes in from outside: on `day`, or the nearest day that can be picked, whatever month is showing; on
	 * the months or the years when those are showing.
	 */
	export async function enter(day: string) {
		if (view !== 'days') return (stopTile() ?? heading())?.focus();
		await focusOn(day > max ? max : min && day < min ? min : day);
	}
	/** The day the focus goes to in a month just picked: the day drawn when it is there, else its first that can be picked. */
	const dayToFocus = (month: string) => (start && monthStart(start) === month && !off(start) ? start : min && month < min ? min : month);
	/**
	 * A click while the keys' focus is in the calendar. What held the focus is redrawn, so the focus is kept in the
	 * calendar and the keys go on working: on the heading after the heading or an arrow, on the day or the tile the
	 * keys would land on after a month or a year. With the focus elsewhere, as in the command box, a click moves none;
	 * nor does one on an arrow that has the focus itself, which isn't redrawn.
	 */
	const held = () => {
		const on = document.activeElement;
		return !!el && on instanceof HTMLElement && el.contains(on) && !on.classList.contains('nav');
	};
	const top = () => heading() ?? stopTile();
	const clickZoom = () => (held() ? void refocus(zoomOut, top) : void zoomOut());
	const clickStep = (n: number) => (held() ? void refocus(() => step(n), top) : step(n));
	const clickYear = (year: number) => (held() ? void refocus(() => pickYear(year), stopTile) : void pickYear(year));
	function clickMonth(month: string) {
		if (!held()) return pickMonth(month);
		const day = dayToFocus(month);
		void refocus(
			() => {
				at = day;
				pickMonth(month);
			},
			() => el?.querySelector<HTMLElement>(`[data-day="${day}"]`)
		);
	}
	async function onkeydown(e: KeyboardEvent) {
		if (!keys || !(e.target instanceof HTMLElement) || e.altKey || e.ctrlKey || e.metaKey) return;
		const target = e.target;
		// Tab picks as Enter does, as it inserts a row in the list; Shift+Tab is left to the browser.
		const picks = e.key === 'Enter' || e.key === ' ' || (e.key === 'Tab' && !e.shiftKey);
		if (target.dataset.day) {
			if (picks) {
				// Enter on a day is the button's own click; Tab does the same.
				if (e.key !== 'Tab') return;
				e.preventDefault();
				if (!off(target.dataset.day)) onday(target.dataset.day);
				return;
			}
			if (!(e.key in STEPS)) return;
			e.preventDefault();
			// Up from the first week, or from the first week that can be picked, goes to the heading on the way back to
			// the list; Left still crosses into the month before.
			const above = addDays(target.dataset.day, -7);
			if (e.key === 'ArrowUp' && (above < monthStart(target.dataset.day) || (!!min && above < min))) return up();
			const wanted = addDays(target.dataset.day, STEPS[e.key]);
			await focusOn(wanted > max ? max : min && wanted < min ? min : wanted);
		} else if (target.classList.contains('tile')) {
			const all = tiles();
			const i = all.indexOf(target);
			if (picks) {
				e.preventDefault();
				if (target.classList.contains('off')) return;
				const month = target.dataset.month;
				if (month) {
					const day = dayToFocus(month);
					await refocus(
						() => {
							at = day;
							pickMonth(month);
						},
						() => el?.querySelector<HTMLElement>(`[data-day="${day}"]`)
					);
				} else await refocus(() => pickYear(Number(target.dataset.year)), stopTile);
			} else if (e.key === 'PageUp' || e.key === 'PageDown') {
				e.preventDefault();
				await page(e.key === 'PageUp' ? -1 : 1, i);
			} else if (e.key in TILE_STEPS) {
				e.preventDefault();
				const to = i + TILE_STEPS[e.key];
				if (to >= 0 && to < all.length) {
					if (!all[to].classList.contains('off')) all[to].focus();
				} else if (e.key === 'ArrowLeft') await page(-1, all.length - 1);
				else if (e.key === 'ArrowRight') await page(1, 0);
				else if (e.key === 'ArrowUp') up();
			}
		} else if (target.dataset.testid === 'month-grid-zoom') {
			if (picks) {
				e.preventDefault();
				await refocus(zoomOut, stopTile);
			} else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'PageUp' || e.key === 'PageDown') {
				e.preventDefault();
				const n = e.key === 'ArrowLeft' || e.key === 'PageUp' ? -1 : 1;
				if (n < 0 ? earlierOff : laterOff) return;
				await refocus(() => step(n), heading);
			} else if (e.key === 'ArrowDown') {
				e.preventDefault();
				(stopTile() ?? el?.querySelector<HTMLElement>('[data-day][tabindex="0"]'))?.focus();
			} else if (e.key === 'ArrowUp') {
				e.preventDefault();
				onexit?.();
			}
		}
	}
</script>

<!-- What can't be picked is `aria-disabled`, not `disabled`: a press on a disabled button reaches no handler, so the command box would lose the focus and its list would close. -->
<!-- The keys of the buttons inside are handled here, in one place. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="cal" bind:this={el} role="group" aria-label="Calendar, UTC days" data-testid="month-grid" tabindex="-1" {onkeydown} onfocusout={(e) => !(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget)) && ((at = null), (moved = { base: '', by: 0 }))}>
	<!-- raw-button: the calendar's earlier arrow -->
	<button class="nav prev" type="button" tabindex={keys && !zoom ? 0 : -1} aria-label="Earlier" title="Earlier" class:off={earlierOff} aria-disabled={earlierOff} onclick={() => !earlierOff && clickStep(-1)}><ChevronLeftIcon size={14} /></button>
	<!-- raw-button: the calendar's later arrow -->
	<button class="nav next" type="button" tabindex={keys && !zoom ? 0 : -1} aria-label="Later" title="Later" class:off={laterOff} aria-disabled={laterOff} onclick={() => !laterOff && clickStep(1)}><ChevronRightIcon size={14} /></button>
	{#if view !== 'days'}
		<div class="month">
			<div class="title">
				<!-- raw-button: the calendar's month heading, which opens its months and years -->
				{#if view === 'months'}<button class="zoom" type="button" tabindex={keys ? 0 : -1} title="Pick a year" data-testid="month-grid-zoom" onclick={clickZoom}>{zoomed.year}<ChevronDownIcon size={12} /></button>
				{:else}{years[0]} – {years[11]}{/if}
			</div>
			<div class="tiles" role="group" aria-label={view === 'months' ? `Months of ${zoomed.year}` : 'Years'} data-testid="month-grid-tiles" data-view={view}>
				{#if view === 'months'}
					{#each yearMonths as month (month)}
						<!-- raw-button: a month or a year, as large as the days it stands in for -->
						<button type="button" class="tile" class:cur={month === first} tabindex={keys && month === monthStop ? 0 : -1} class:off={monthOff(month)} aria-disabled={monthOff(month)} aria-label={monthLabel(month)} data-month={month} onclick={() => !monthOff(month) && clickMonth(month)}>{monthShort(month)}</button>
					{/each}
				{:else}
					{#each years as year (year)}
						<!-- raw-button: a month or a year, as large as the days it stands in for -->
						<button type="button" class="tile" class:cur={year === yearOf(first)} tabindex={keys && year === yearStop ? 0 : -1} class:off={yearOff(year)} aria-disabled={yearOff(year)} data-year={year} onclick={() => !yearOff(year) && clickYear(year)}>{year}</button>
					{/each}
				{/if}
			</div>
		</div>
	{:else}
	{#each months as month (month)}
		<div class="month">
			<div class="title">
				<!-- raw-button: the calendar's month heading, which opens its months and years -->
				{#if zoom}<button class="zoom" type="button" tabindex={keys ? 0 : -1} title="Pick a month or year" data-testid="month-grid-zoom" onclick={clickZoom}>{monthLabel(month)}<ChevronDownIcon size={12} /></button>{:else}{monthLabel(month)}{/if}</div>
			<div class="days" role="grid" aria-label={monthLabel(month)}>
				{#each ['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'] as weekday (weekday)}<span class="weekday" aria-hidden="true">{weekday}</span>{/each}
				{#each cells(month) as day, i (i)}
					{#if day}
						{@const inside = !!drawn.from && !!drawn.to && day >= drawn.from && day <= drawn.to}
						{@const edge = day === drawn.from || day === drawn.to}
						<!-- raw-button: a day of the calendar, which writes itself into the command -->
						<button
							type="button"
							class="day"
							class:inside
							class:edge
							class:first={day === drawn.from}
							class:last={day === drawn.to}
							class:soft={soft && day !== start}
							class:mark={single && day === mark && day !== start}
							class:today={day === today}
							data-day={day}
							tabindex={keys && day === focusDay ? 0 : -1}
							class:off={off(day)}
							aria-disabled={off(day)}
							aria-pressed={edge}
							aria-label={day}
							title={day === today ? "Today isn't over, so a range can't hold it" : single && day === mark ? markLabel : undefined}
							onclick={() => !off(day) && ((at = null), onday(day))}>{Number(day.slice(8))}</button
						>
					{:else}<span></span>{/if}
				{/each}
			</div>
		</div>
	{/each}
	{/if}
</div>

<style>
	.cal {
		position: relative;
		display: inline-flex;
		gap: 20px;
	}
	.title {
		height: 24px;
		margin-bottom: 4px;
		color: var(--foreground);
		font-size: 12.5px;
		font-weight: 600;
		line-height: 24px;
		text-align: center;
	}
	.zoom {
		display: inline-flex;
		height: 24px;
		align-items: center;
		gap: 3px;
		padding: 0 4px 0 7px;
		border-radius: var(--radius);
		font-weight: 600;
	}
	.zoom :global(svg) {
		color: var(--sb-text-faint);
	}
	.zoom:hover,
	.zoom:focus-visible {
		background: var(--sb-hover);
		outline: none;
	}
	/* As large as six weeks of days, so the list doesn't move when the months or the years show. */
	.tiles {
		display: grid;
		width: 210px;
		height: 194px;
		grid-template-columns: repeat(3, 1fr);
		grid-template-rows: repeat(4, 1fr);
		gap: 2px;
	}
	.tile {
		border-radius: var(--radius);
		color: var(--foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.tile:hover:not(.off) {
		background: var(--sb-hover);
	}
	.tile.off {
		cursor: default;
		color: var(--sb-text-faint);
		opacity: 0.45;
	}
	/* The month or the year the days were on. */
	.tile.cur {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 60%, transparent);
		font-weight: 600;
	}
	.nav {
		position: absolute;
		top: 0;
		display: inline-flex;
		padding: 5px;
		border-radius: var(--radius);
		color: var(--muted-foreground);
	}
	.nav.prev {
		left: 0;
	}
	.nav.next {
		right: 0;
	}
	.nav:hover:not(.off),
	.nav:focus-visible {
		background: var(--sb-hover);
		color: var(--foreground);
		outline: none;
	}
	.nav.off {
		cursor: default;
		opacity: 0.35;
	}
	.days {
		display: grid;
		grid-template-columns: repeat(7, 30px);
		grid-auto-rows: 26px;
		row-gap: 2px;
	}
	.weekday {
		align-self: center;
		color: var(--sb-text-faint);
		font-size: 10.5px;
		font-weight: 600;
		text-align: center;
		text-transform: uppercase;
	}
	.day {
		display: flex;
		height: 26px;
		align-items: center;
		justify-content: center;
		color: var(--foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.day:hover:not(.off):not(.edge) {
		background: var(--sb-hover);
	}
	.day.off {
		cursor: default;
		color: var(--sb-text-faint);
		opacity: 0.45;
	}
	.day.today {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.day.inside {
		background: color-mix(in srgb, var(--primary) 18%, transparent);
	}
	.day.edge {
		background: var(--primary);
		color: var(--primary-foreground);
	}
	.day.first {
		border-radius: var(--radius) 0 0 var(--radius);
	}
	.day.last {
		border-radius: 0 var(--radius) var(--radius) 0;
	}
	.day.first.last {
		border-radius: var(--radius);
	}
	/* One day at a time: the range's other end, ringed. */
	.day.mark {
		border-radius: var(--radius);
		box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--primary) 60%, transparent);
	}
	/* An end the command doesn't hold yet: lighter, its last day outlined. */
	.day.soft.inside {
		background: color-mix(in srgb, var(--primary) 9%, transparent);
	}
	.day.soft.edge {
		background: color-mix(in srgb, var(--primary) 9%, transparent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 55%, transparent);
		color: var(--foreground);
	}
	/* Touch: days tall enough to tap. */
	@media (pointer: coarse) {
		.days {
			grid-template-columns: repeat(7, 38px);
			grid-auto-rows: 36px;
		}
		.day {
			height: 36px;
		}
		.tiles {
			width: 266px;
			height: 264px;
		}
	}
	/* The keyboard's place: a ring, drawn over the hover's background. */
	.cal:focus {
		outline: none;
	}
	.day:focus-visible,
	.tile:focus-visible,
	.zoom:focus-visible,
	.nav:focus-visible {
		position: relative;
		outline: 2px solid var(--ring, var(--primary));
		outline-offset: 1px;
	}
	.nav:focus-visible {
		position: absolute;
	}
</style>
