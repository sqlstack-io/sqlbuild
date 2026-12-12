<script lang="ts" generics="T">
	import { untrack, type Snippet } from 'svelte';
	import { browser } from '$app/environment';
	import type { Resource } from '$lib/state/resource.svelte';
	import LoadRow from './load-row.svelte';
	import { createVirtualRows } from './virtual-rows.svelte';
	import { WINDOW_ABOVE, cellClasses, resizedWidth, tableMinWidth, type ColumnResize, type TableColumn } from './table-columns';

	// The one list table. Every list uses it, so they all fit the page (scrolling sideways only below
	// one minimum width), keep a sticky header lined up with the rows, draw only the rows in view above
	// 200 rows, cut long cells with the full text on hover, and show the same loading and empty states.
	// `row` draws one `<tr>`; its cells follow `columns` in order. `embedded` draws a table inside a
	// panel that scrolls with its page instead of on its own.
	let {
		columns,
		rows,
		key,
		row,
		head,
		resource,
		loading = false,
		error = null,
		empty,
		rowHeight,
		embedded = false,
		class: className = '',
		label,
		windowAbove = WINDOW_ABOVE,
		overscan = 8,
		onwindow,
		after,
		emptyRow,
		pinned
	}: {
		columns: TableColumn[];
		rows: readonly T[];
		key: (item: T) => string | number;
		row: Snippet<[T, number]>;
		/** A header cell drawn instead of a column's label, e.g. a select-all checkbox. */
		head?: Snippet<[TableColumn]>;
		resource?: Resource<unknown>;
		loading?: boolean;
		error?: string | null;
		empty: string;
		/** A fixed row height for a windowed list, which keeps its rows to it. Without one, a long list
		 *  windows by the average height of the rows it has drawn, so rows may differ, e.g. a log line
		 *  with its queries opened under it. */
		rowHeight?: number;
		embedded?: boolean;
		class?: string;
		label?: string;
		/** Window lists longer than this; 0 windows every list, as an endless list does. */
		windowAbove?: number;
		/** Rows drawn beyond the view on either side of a windowed list. */
		overscan?: number;
		/** The rows drawn, as indices into `rows`; an endless list loads more as the end comes into view. */
		onwindow?: (range: { first: number; last: number }) => void;
		/** Rows after the list, such as "Loading more…". */
		after?: Snippet;
		/** Drawn instead of the shared loading and empty rows when the list is empty. */
		emptyRow?: Snippet;
		/** An embedded list's header stays in view as its page scrolls, this many pixels below the page's top,
		 *  as under a toolbar pinned there too. A list too wide for its panel scrolls sideways instead. */
		pinned?: number;
	} = $props();

	// ---- resizable columns: fitted to their longest text, or as wide as the reader dragged them ----
	let dragged = $state<Record<string, number | null>>({});
	let fitted = $state<Record<string, number>>({});
	function savedWidth(r: ColumnResize): number | null {
		if (r.key in dragged) return dragged[r.key];
		const n = browser ? Number(localStorage.getItem(r.key)) : NaN;
		return n > 0 ? n : null;
	}
	let wrapWidth = $state(0);
	// Only a list that fits its columns to its panel watches the panel's width, and only once it is drawn.
	const watchesWidth = $derived(pinned !== undefined || columns.some((c) => c.resize));
	function panelWidth(el: HTMLElement) {
		if (!watchesWidth) return;
		const ro = new ResizeObserver(() => (wrapWidth = el.clientWidth));
		ro.observe(el);
		return () => ro.disconnect();
	}
	// The panel's room for the resizable columns once the others have their least. Within it the header can pin;
	// past it the list would scroll sideways, so wanted widths give way in proportion, down to their least.
	const room = $derived(wrapWidth ? wrapWidth - tableMinWidth(columns.filter((c) => !c.resize), 0) : Infinity);
	/** The columns with each resizable one's width in pixels. */
	const sized = $derived.by(() => {
		if (!columns.some((c) => c.resize)) return columns;
		const w = columns.map((c) => (c.resize ? resizedWidth(c.resize, savedWidth(c.resize), fitted[c.id] ?? null) : 0));
		let over = w.reduce((a, b) => a + b, 0) - room;
		// Fitted columns give way first, then ones the reader dragged before, and the one being resized last, so it
		// follows the pointer; each gives in proportion to what it has above its least.
		const order = (r: ColumnResize) => (savedWidth(r) === null ? 0 : r.key === resizing ? 2 : 1);
		for (const pass of [0, 1, 2]) {
			const give = columns.flatMap((c, i) => (c.resize && order(c.resize) === pass ? [i] : []));
			const spare = give.reduce((sum, i) => sum + w[i] - columns[i].resize!.min, 0);
			if (over <= 0 || spare <= 0) continue;
			const share = Math.min(1, over / spare);
			for (const i of give) w[i] -= (w[i] - columns[i].resize!.min) * share;
			over -= Math.min(over, spare);
		}
		return columns.map((c, i) => (c.resize ? { ...c, width: `${Math.floor(w[i])}px` } : c));
	});
	/** The widest a resizable column can be with the list still fitting: the others give way down to their least. */
	const widest = (r: ColumnResize) => Math.min(r.max, room - columns.reduce((sum, c) => sum + (c.resize && c.resize.key !== r.key ? c.resize.min : 0), 0));
	/** The column last resized by drag or key. */
	let resizing = $state<string | null>(null);
	function setWidth(r: ColumnResize, w: number) {
		resizing = r.key;
		const width = Math.round(Math.max(r.min, Math.min(widest(r), w)));
		dragged[r.key] = width;
		localStorage.setItem(r.key, String(width));
	}
	/** Forgets the dragged width, so the column fits its longest text again. */
	function fitAgain(r: ColumnResize) {
		dragged[r.key] = null;
		localStorage.removeItem(r.key);
	}
	let drag: { r: ColumnResize; x: number; w: number } | null = null;
	function onresizekey(e: KeyboardEvent, r: ColumnResize, w: number) {
		const step = e.shiftKey ? 64 : 16;
		if (e.key === 'ArrowLeft') setWidth(r, w - step);
		else if (e.key === 'ArrowRight') setWidth(r, w + step);
		else if (e.key === 'Enter') fitAgain(r);
		else return;
		e.preventDefault();
	}
	let tableEl = $state<HTMLTableElement>();
	let canvas: HTMLCanvasElement | undefined;
	const hasRows = $derived(rows.length > 0);
	// Fitted again once the page's fonts load, as a name measured in a stand-in font comes out the wrong width.
	let fontsLoaded = $state(false);
	$effect(() => void document.fonts.ready.then(() => (fontsLoaded = true)));
	// Measured in the font of a drawn cell, with its padding.
	$effect(() => {
		const el = tableEl;
		const want = columns.flatMap((c, i) => (c.resize ? [{ c, i, fit: c.resize.fit }] : []));
		if (!el || !want.length || !hasRows) return;
		void fontsLoaded;
		const ctx = (canvas ??= document.createElement('canvas')).getContext('2d');
		const drawn = [...(el.tBodies[0]?.rows ?? [])].filter((tr) => tr.cells.length === columns.length);
		if (!ctx || !drawn.length) return;
		const next: Record<string, number> = {};
		for (const { c, i, fit } of want) {
			// The first cell that shows a name, for its font; else the column's first cell.
			const cell = drawn.find((tr) => tr.cells[i].querySelector('.mid'))?.cells[i] ?? drawn[0].cells[i];
			const style = getComputedStyle(cell);
			const inner = cell.querySelector<HTMLElement>('.mid') ?? cell;
			// Not the `font` shorthand: it reads empty when a font property it can't express is set, such as tabular figures.
			const f = getComputedStyle(inner);
			ctx.font = `${f.fontStyle} ${f.fontWeight} ${f.fontSize} ${f.fontFamily}`;
			// A long list measures only its longest names: in a monospaced font they are the widest.
			let most = 0;
			if (fit.length > 200) for (const t of fit) if (t.length > most) most = t.length;
			let text = 0;
			let measured = 0;
			for (const t of fit) if (t.length >= most - 4 && measured++ < 200) text = Math.max(text, ctx.measureText(t).width);
			next[c.id] = Math.ceil(text + Number.parseFloat(style.paddingLeft) + Number.parseFloat(style.paddingRight) + 2);
		}
		const now = untrack(() => fitted);
		if (Object.keys(next).some((k) => next[k] !== now[k])) fitted = { ...now, ...next };
	});

	const isWindowed = $derived(rows.length > windowAbove);
	// Rows drawn, and the height they took: the average sizes the spacers for rows not drawn. It is the
	// mean over every row measured so far and moves only by whole pixels, because the spacer above the
	// window is that average times every row before it: a fraction of a pixel there moves the drawn rows
	// by hundreds on a long live list.
	let average = $state(44);
	const measured = { rows: 0, height: 0 };
	const fixed = untrack(() => rowHeight);
	const win = createVirtualRows(fixed ?? (() => average), () => rows.length, untrack(() => overscan));
	const first = $derived(isWindowed ? win.first : 0);
	const last = $derived(isWindowed ? win.last : rows.length);
	const shown = $derived(rows.slice(first, last));
	$effect(() => onwindow?.({ first, last }));
	const minWidth = $derived(tableMinWidth(sized, embedded ? 0 : undefined));
	// A box that scrolls sideways is the one a sticky header sticks to, so a pinned header needs a list that
	// fits, as resizable columns make room to: then nothing is lost by clipping it sideways rather than scrolling it.
	// A panel too narrow for every column's least, as on a phone, scrolls sideways with its header unpinned.
	const pins = $derived(embedded && pinned !== undefined && wrapWidth >= minWidth);
	/** Each column's cell classes, worked out once per set of columns rather than for every cell drawn. */
	const columnClasses = $derived(columns.map(cellClasses));
	// A plain resource-like state for lists that load some other way.
	const loadState = $derived<Resource<unknown>>(resource ?? { data: loading ? undefined : rows, error, loading, refresh: () => {} });

	/** Gives each body cell its column's classes, as rows are drawn and redrawn, and measures the rows. */
	function cells(tbody: HTMLTableSectionElement) {
		const measure = () => {
			if (fixed !== undefined || !shown.length) return;
			const spacers = [...tbody.rows].filter((r) => r.classList.contains('spacer') || r.classList.contains('load-row'));
			const height = tbody.getBoundingClientRect().height - spacers.reduce((sum, r) => sum + r.getBoundingClientRect().height, 0);
			if (height <= 0) return;
			measured.rows += shown.length;
			measured.height += height;
			const mean = Math.max(20, measured.height / measured.rows);
			if (Math.abs(mean - average) >= 1) average = Math.round(mean);
		};
		const ro = new ResizeObserver(measure);
		ro.observe(tbody);
		// A row spanning columns, such as an opened statement's SQL, styles itself.
		const own = (tr: HTMLTableRowElement) => !tr.classList.contains('load-row') && !tr.classList.contains('spacer') && ![...tr.cells].some((td) => td.colSpan > 1);
		// Adding a class a cell already has still writes the attribute, so skip it.
		const styleCell = (td: HTMLTableCellElement, i: number) => {
			for (const c of columnClasses[i] ?? []) if (!td.classList.contains(c)) td.classList.add(c);
		};
		const style = (rows: Iterable<HTMLTableRowElement>) => {
			for (const tr of rows) if (own(tr)) [...tr.cells].forEach(styleCell);
		};
		style(tbody.rows);
		// Only the rows a change added or redrew: a scrolled window swaps a few rows, not every row drawn. A cell
		// whose class the row sets from an expression has it replaced whole, so that cell is styled again too.
		const observer = new MutationObserver((records) => {
			const changed = new Set<HTMLTableRowElement>();
			for (const r of records) {
				if (r.type === 'attributes') {
					const td = r.target;
					if (td instanceof HTMLTableCellElement && td.parentElement instanceof HTMLTableRowElement && td.parentElement.parentElement === tbody && own(td.parentElement)) styleCell(td, td.cellIndex);
					continue;
				}
				const tr = r.target instanceof Element ? r.target.closest('tr') : null;
				if (tr && tr.parentElement === tbody) changed.add(tr);
				for (const added of r.addedNodes) if (added instanceof HTMLTableRowElement && added.parentElement === tbody) changed.add(added);
			}
			style(changed);
			// What styling just wrote is all these records hold: nothing else runs inside this callback.
			observer.takeRecords();
		});
		observer.observe(tbody, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
		return () => {
			observer.disconnect();
			ro.disconnect();
		};
	}

	/** Shows cut text's full value on hover: the nearest cell, or line in a cell, cut with an ellipsis. */
	function fullText(e: MouseEvent) {
		const table = e.currentTarget as HTMLElement;
		for (let el = e.target as HTMLElement | null; el && el !== table && el.tagName !== 'TR'; el = el.parentElement) {
			// A title set here is refreshed on each hover, so it follows live text and a wider window.
			const ours = 'fullText' in el.dataset;
			if (el.title && !ours) return;
			if (el.scrollWidth <= el.clientWidth || getComputedStyle(el).textOverflow !== 'ellipsis') {
				if (ours) {
					el.removeAttribute('title');
					delete el.dataset.fullText;
				}
				continue;
			}
			const text = el.textContent?.replace(/\s+/g, ' ').trim();
			if (text) {
				el.title = text;
				el.dataset.fullText = '';
			}
			return;
		}
	}
	function hoverText(el: HTMLElement) {
		el.addEventListener('mouseover', fullText);
		return () => el.removeEventListener('mouseover', fullText);
	}
	// A list wider than its panel fades at the edge it hides columns past, as an overlay scrollbar may not show until
	// scrolled. A scrollbar that takes room shows the hidden columns itself, and a fade would dim it, so it has none.
	function edges(el: HTMLElement) {
		let frame = 0;
		const mark = () => {
			frame = 0;
			const overlay = el.offsetWidth === el.clientWidth && el.offsetHeight === el.clientHeight;
			el.classList.toggle('more-left', overlay && el.scrollLeft > 1);
			el.classList.toggle('more-right', overlay && el.scrollLeft + el.clientWidth < el.scrollWidth - 1);
		};
		const soon = () => (frame ||= requestAnimationFrame(mark));
		const ro = new ResizeObserver(soon);
		ro.observe(el);
		if (el.firstElementChild) ro.observe(el.firstElementChild);
		el.addEventListener('scroll', soon, { passive: true });
		return () => {
			cancelAnimationFrame(frame);
			ro.disconnect();
			el.removeEventListener('scroll', soon);
		};
	}
	// A list inside a panel scrolls with its page, so its window follows the page's scroller.
	const scroller = (el: HTMLElement) => (embedded ? win.attachWithin(el) : win.attach(el));
</script>

<div class="sb-table-scroll" class:embedded class:pins style:--pin-top={pins ? `${pinned}px` : undefined} {@attach panelWidth} {@attach scroller} {@attach edges}>
	<table bind:this={tableEl} class="sb-list sb-table {className}" class:windowed={isWindowed} class:fixed-rows={isWindowed && fixed !== undefined} style:min-width="{minWidth}px" style:--row-h={fixed ? `${fixed}px` : undefined} aria-label={label} {@attach hoverText}>
		<colgroup>
			{#each sized as c (c.id)}<col style:width={c.width} />{/each}
		</colgroup>
		<thead>
			<tr>
				{#each sized as c (c.id)}
					<th class={[c.class, c.align === 'right' && 'num']} title={c.title} aria-label={c.resize ? c.label : undefined}
						>{#if head && !c.label}{@render head(c)}{:else}{c.label}{/if}{#if c.resize}
							{@const r = c.resize}
							{@const w = Number.parseFloat(c.width!)}
							<!-- The column's edge: drag it or use the arrow keys; a double-click fits it to its longest name again. -->
							<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
							<div
								class="col-resize"
								role="separator"
								aria-orientation="vertical"
								aria-label="{c.label} column width"
								aria-valuemin={r.min}
								aria-valuemax={Math.max(r.min, widest(r))}
								aria-valuenow={w}
								tabindex="0"
								title="Drag to resize; double-click to fit the names"
								data-testid="col-resize-{c.id}"
								onkeydown={(e) => onresizekey(e, r, w)}
								ondblclick={() => fitAgain(r)}
								onpointerdown={(e) => {
									if (e.button !== 0) return;
									e.currentTarget.setPointerCapture(e.pointerId);
									drag = { r, x: e.clientX, w };
								}}
								onpointermove={(e) => drag && setWidth(drag.r, drag.w + e.clientX - drag.x)}
								onpointerup={() => (drag = null)}
								onpointercancel={() => (drag = null)}
								onlostpointercapture={() => (drag = null)}
							></div>
						{/if}</th
					>
				{/each}
			</tr>
		</thead>
		<tbody {@attach cells}>
			{#if first > 0}<tr class="spacer" style:height="{win.before}px"><td colspan={columns.length}></td></tr>{/if}
			{#each shown as item, i (key(item))}
				{@render row(item, first + i)}
			{:else}
				{#if emptyRow}{@render emptyRow()}{:else}<LoadRow colspan={columns.length} resource={loadState} {empty} />{/if}
			{/each}
			{#if isWindowed && last < rows.length}<tr class="spacer" style:height="{win.after}px"><td colspan={columns.length}></td></tr>{/if}
			{#if after && rows.length}{@render after()}{/if}
		</tbody>
	</table>
</div>

<style>
	.sb-table-scroll {
		min-height: 0;
		flex: 1;
		overflow: auto;
	}
	.sb-table-scroll:global(.more-right) {
		mask-image: linear-gradient(to right, #000 calc(100% - 40px), transparent);
	}
	.sb-table-scroll:global(.more-left) {
		mask-image: linear-gradient(to left, #000 calc(100% - 40px), transparent);
	}
	.sb-table-scroll:global(.more-left.more-right) {
		mask-image: linear-gradient(to right, transparent, #000 40px, #000 calc(100% - 40px), transparent);
	}
	.sb-table-scroll.embedded {
		flex: none;
		overflow-x: auto;
		overflow-y: visible;
	}
	/* Clipped, not scrolled: the header then sticks to the page's scroller, under the page's own pinned toolbar. */
	.sb-table-scroll.embedded.pins {
		overflow-x: clip;
	}
	.pins th {
		top: var(--pin-top);
	}
	/* Inside the header cell, which clips what spills past it; the line marks the column's right edge. */
	.col-resize {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		z-index: 1;
		width: 9px;
		cursor: col-resize;
		touch-action: none;
	}
	.col-resize::after {
		position: absolute;
		top: 8px;
		right: 0;
		bottom: 8px;
		width: 1px;
		background: var(--border);
		content: '';
	}
	.col-resize:hover::after,
	.col-resize:focus-visible::after {
		width: 2px;
		background: var(--primary);
	}
	.col-resize:focus-visible {
		outline: none;
	}
	.sb-table {
		width: 100%;
		table-layout: fixed;
	}
	.sb-table :global(td.trunc) {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sb-table :global(td.wrap) {
		overflow-wrap: anywhere;
	}
	.sb-table.fixed-rows :global(tbody tr:not(.spacer):not(.load-row)) {
		height: var(--row-h);
	}
	.sb-table.fixed-rows :global(tbody td) {
		padding-top: 4px;
		padding-bottom: 4px;
	}
	.spacer,
	.spacer td {
		padding: 0 !important;
		border: 0 !important;
	}
	.sb-table :global(tbody tr.spacer:hover) {
		background: transparent;
	}
</style>
