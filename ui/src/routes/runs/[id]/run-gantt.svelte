<script lang="ts">
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Button from '$lib/components/ui/button/button.svelte';
	import { to } from '$lib/paths';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { onMount, tick, untrack } from 'svelte';
	import type { RunNode } from '$lib/api';
	import { nodeActionLabel, nodeLabel, nodeStatusTone } from '$lib/operate/labels';
	import { axisTicks as ticksFor, formatSpan, formatTick, rowsText, tickStep as stepFor } from './utils';
	import type { PreparingSpan } from './utils/preparing';

	export type GanttGroup = { runId: string; label: string; tone: string; href: string };

	let {
		nodes,
		origin,
		preparing = null,
		now,
		selected = [],
		excluded = [],
		groups = [],
		active = false,
		skipText: causeOf = () => null,
		tag = () => null,
		onselect,
		onopen,
		focus = null,
		opened = null
	}: {
		nodes: RunNode[];
		/** Time zero of the axis (ms): the worker's launch, else the first node's start. */
		origin: number;
		/** The worker's preparation before its first node, drawn as the first row. */
		preparing?: PreparingSpan | null;
		now: number;
		selected?: string[];
		/** Nodes the selection leaves out (`--exclude`): struck through, faintly. */
		excluded?: string[];
		/** Child runs of a group, to section the rows. */
		groups?: GanttGroup[];
		/** The run is still going, so a node that hasn't started is waiting, not left out. */
		active?: boolean;
		/** A quiet tag after the name: a group run's member job. */
		tag?: (n: RunNode) => string | null;
		/** Why a node was skipped, on one line, chain included; null for the plain status. */
		skipText?: (nodeKey: string) => string | null;
		/** A window to zoom to, in ms since the epoch, such as an opened job's; null for the whole run. */
		focus?: { start: number; end: number } | null;
		/** The tick box: adds the node to the selection, or takes it out. */
		onselect: (nodeKey: string) => void;
		/** A click on the row, its name or its bar: opens the node (the drawer, and the log narrowed to it). */
		onopen: (nodeKey: string) => void;
		/** The node open in the drawer, marked on its row. */
		opened?: string | null;
	} = $props();

	const startOf = (n: RunNode) => (n.startedAt ? (Date.parse(n.startedAt) - origin) / 1000 : null);
	const endOf = (n: RunNode) => (n.startedAt ? ((n.endedAt ? Date.parse(n.endedAt) : now) - origin) / 1000 : null);
	/** The last end among the nodes that ended, and whether any still runs: worked out when the nodes change, not on each tick. */
	const ends = $derived.by(() => {
		let ended = 0;
		let running = false;
		for (const n of nodes) {
			if (!n.startedAt) continue;
			if (n.endedAt) ended = Math.max(ended, (Date.parse(n.endedAt) - origin) / 1000);
			else running = true;
		}
		return { ended, running };
	});
	// A running node ends now, so a tick reads the clock once for all of them, and a run with none running not at all.
	const total = $derived(Math.max(1, preparing ? (preparing.end - origin) / 1000 : 0, ends.ended, ends.running ? (now - origin) / 1000 : 0));

	// Pixels-per-second with zoom and horizontal scroll; zoom 1 fits the run to the width.
	let zoom = $state(1);
	const ZOOM_MIN = 1;
	const ZOOM_MAX = 60;
	let viewportW = $state(900);
	let measureEl = $state<HTMLDivElement>();
	let ganttEl = $state<HTMLDivElement>();
	let gutterW = $state(250);
	let gutterDragging = $state(false);
	let scrolledX = $state(false);
	const GUTTER_MIN = 140;
	const GUTTER_MAX = 720;

	const trackBaseW = $derived(Math.max(120, viewportW - gutterW - 24));
	const trackW = $derived(trackBaseW * zoom);
	const pxPerSec = $derived(trackW / (total * 1.08));
	const xOf = (sec: number) => sec * pxPerSec;
	/** A bar's duration reads on its right unless it would run past the row, which ends 24px past the
	 * track and clips what overflows (`content-visibility`); then it reads on the bar's left if there is
	 * more room there. */
	let durCtx: CanvasRenderingContext2D | null = null;
	function durFlips(text: string, start: number, end: number): boolean {
		durCtx ??= document.createElement('canvas').getContext('2d');
		if (!durCtx) return false;
		durCtx.font = '11.5px "Inter Variable", sans-serif';
		// Labels set tabular figures, which a canvas can't, so zeros stand in for the digits.
		const width = Math.ceil(durCtx.measureText(text.replace(/[0-9]/g, '0')).width) + 1;
		const right = trackW + 24 - xOf(end) - 8;
		return width > right && xOf(start) - 8 > right;
	}
	const tickStep = $derived(stepFor(total, Math.max(4, Math.floor(trackW / 110))));
	const axisTicks = $derived(ticksFor(total, tickStep));

	function autoFit(): number {
		const ctx = document.createElement('canvas').getContext('2d');
		if (!ctx) return 250;
		ctx.font = '12px "IBM Plex Mono", ui-monospace, monospace';
		// A member tag adds about 7px a character (11px sans) and its gap.
		const widest = Math.max(0, ...nodes.map((n) => ctx.measureText(nodeLabel(n.nodeKey)).width + (tag(n) ? tag(n)!.length * 6.2 + 12 : 0)));
		// Names are never cut: the column fits the longest, up to the most it may take.
		return Math.min(GUTTER_MAX, Math.max(GUTTER_MIN, Math.ceil(widest) + 84));
	}

	onMount(() => {
		gutterW = autoFit();
		const el = measureEl;
		const sc = ganttEl;
		if (!el || !sc) return;
		// The width the rows can use: the scroller's, less its vertical scrollbar where the system draws
		// one (not the box around it), so the last bars and their durations are never under it.
		const measure = () => (viewportW = Math.min(el.clientWidth, sc.clientWidth || el.clientWidth));
		const ro = new ResizeObserver(measure);
		ro.observe(el);
		ro.observe(sc);
		measure();
		return () => ro.disconnect();
	});

	// A focus window fits the track and scrolls to its start; a cleared one shows the whole run again.
	let focused = false;
	$effect(() => {
		const win = focus;
		untrack(() => {
			if (!win && !focused) return;
			focused = !!win;
			zoom = win ? Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, (total * 1.08) / Math.max(1, (win.end - win.start) / 1000))) : 1;
			void tick().then(() => ganttEl && (ganttEl.scrollLeft = win ? xOf((win.start - origin) / 1000) : 0));
		});
	});

	function zoomBy(f: number) {
		zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom * f));
	}

	function onGutter(e: PointerEvent) {
		if (!gutterDragging || !ganttEl) return;
		gutterW = Math.min(GUTTER_MAX, Math.max(GUTTER_MIN, e.clientX - ganttEl.getBoundingClientRect().left));
	}

	// Rows run in start order, so the bars read as a cascade; nodes that never started go last.
	const ordered = $derived([...nodes].sort((a, b) => (a.startedAt ?? '\uffff').localeCompare(b.startedAt ?? '\uffff')));

	type Row = { type: 'group'; group: GanttGroup; count: number } | { type: 'node'; node: RunNode };
	/** Job runs whose node rows are folded away. */
	let collapsed = $state<Set<string>>(new Set());
	function toggleGroup(runId: string) {
		const next = new Set(collapsed);
		if (!next.delete(runId)) next.add(runId);
		collapsed = next;
	}
	const rows = $derived.by((): Row[] => {
		if (groups.length < 2) return ordered.map((node) => ({ type: 'node', node }));
		return groups.flatMap((group): Row[] => {
			const own = ordered.filter((n) => n.runId === group.runId);
			const head: Row = { type: 'group', group, count: own.length };
			return collapsed.has(group.runId) ? [head] : [head, ...own.map((node): Row => ({ type: 'node', node }))];
		});
	});

	// Only the rows on screen are drawn, with a few either side, so a large run draws as many rows as a
	// small one. Every row is ROW high and the rows start below the axis and the Preparing row, so the
	// rows above the window are one padding of the full-height list.
	const ROW = 32;
	const OVERSCAN = 8;
	const AXIS = 28;
	let scrollTop = $state(0);
	let viewHeight = $state(600);
	const rowsTop = $derived(AXIS + (preparing ? ROW : 0));
	// Where the window will be once the browser clamps a scroll left past the end of a list that just got
	// shorter, so its last rows are drawn at once rather than after a scroll event for every window between.
	const top = $derived(Math.max(0, Math.min(scrollTop, rowsTop + rows.length * ROW - viewHeight)));
	const first = $derived(Math.max(0, Math.floor((top - rowsTop) / ROW) - OVERSCAN));
	const last = $derived(Math.min(rows.length, Math.ceil((top - rowsTop + viewHeight) / ROW) + OVERSCAN));
	const inView = $derived(rows.slice(first, last));
	let frame = 0;
	function onscroll(e: Event & { currentTarget: HTMLDivElement }) {
		scrolledX = e.currentTarget.scrollLeft > 1;
		if (frame) return;
		frame = requestAnimationFrame(() => {
			frame = 0;
			if (ganttEl) scrollTop = ganttEl.scrollTop;
		});
	}

	/** What a clone or janitor run did to the node, where its status doesn't already say it. */
	const actionOf = (n: RunNode) => (n.action ? nodeActionLabel[n.action] : null);

	function skipText(n: RunNode): string {
		const cause = causeOf(n.nodeKey);
		if (cause) return cause;
		if (n.status === 'skipped' && n.skippedBecauseOf) {
			const across = n.skippedBecauseOf.runId !== n.runId;
			return `skipped: ${n.skippedBecauseOf.nodeKey} failed${across ? ` in ${n.skippedBecauseOf.jobKey ?? n.skippedBecauseOf.runId}` : ''}`;
		}
		if (n.status === 'pending') return active ? 'Waiting' : 'Not run';
		if (n.status === 'not_run') return 'Not run';
		if (n.status === 'cancelled') return 'Cancelled';
		return actionOf(n) ?? n.status;
	}
</script>

<div class="gantt" data-testid="run-gantt">
<div class="gantt-head">
	<div class="zoom">
		<Button variant="ghost" size="icon-sm" onclick={() => zoomBy(1 / 1.5)} disabled={zoom <= ZOOM_MIN} title="Zoom out" aria-label="Zoom out"><MinusIcon /></Button>
		<input type="range" min={ZOOM_MIN} max={ZOOM_MAX} step="0.1" bind:value={zoom} title="Zoom" />
		<Button variant="ghost" size="icon-sm" onclick={() => zoomBy(1.5)} disabled={zoom >= ZOOM_MAX} title="Zoom in" aria-label="Zoom in"><PlusIcon /></Button>
	</div>
	<Button size="sm" onclick={() => ((zoom = 1), ganttEl && (ganttEl.scrollLeft = 0))} disabled={zoom === 1} title="Back to the whole run, from its start">Reset view</Button>
</div>

<div class="pane">
	<div bind:this={measureEl} class="probe"></div>
	<div bind:this={ganttEl} class="sb-scroll scroller" class:select-none={gutterDragging} bind:clientHeight={viewHeight} {onscroll}>
		<!-- Bars are placed by their times in seconds and one --pps (pixels per second), so zooming changes one value, not every bar. -->
		<div class="content" style:width="{gutterW + trackW + 24}px" style:--pps={pxPerSec} style:--track-w="{trackW}px">
			<div class="grid" style:left="{gutterW}px" style:width="{trackW}px">
				{#each axisTicks as tk (tk)}<span style:left="{xOf(tk)}px"></span>{/each}
			</div>
			<div class="axis">
				<div class="gutter axis-gutter" class:shadow={scrolledX} style:width="{gutterW}px">Node</div>
				<div class="axis-track" style:width="{trackW}px">
					{#each axisTicks as tk (tk)}<span class:first={tk === 0} style:left="{xOf(tk)}px">{formatTick(tk, tickStep)}</span>{/each}
				</div>
			</div>
			<div
				class="gutter-handle"
				style:left="{gutterW}px"
				onpointerdown={(e) => {
					gutterDragging = true;
					(e.target as HTMLElement).setPointerCapture(e.pointerId);
				}}
				onpointermove={onGutter}
				onpointerup={() => (gutterDragging = false)}
				ondblclick={() => (gutterW = autoFit())}
				role="separator"
				aria-label="Resize the node column (double-click to fit)"
				tabindex="-1"
			></div>
			{#if preparing}
				{@const s = (preparing.start - origin) / 1000}
				{@const e = (preparing.end - origin) / 1000}
				{@const dur = `${formatSpan(e - s)}${preparing.live ? ' so far' : ''}`}
				<!-- The worker's start, compile, connection and plan before its first node runs; its steps are in the log. -->
				<div class="row prep" title={preparing.steps.length ? preparing.steps.join('\n') : 'Starting the worker, compiling and planning'}>
					<span class="gutter cell faint" class:shadow={scrolledX} style:width="{gutterW}px">Preparing</span>
					<span class="track">
						<span class="bar prep-bar" class:live={preparing.live} style:--s={s} style:--e={e}></span>
						<span class="dur" style:--s={s} style:--e={e} class:flip={durFlips(dur, s, e)}>{dur}</span>
					</span>
				</div>
			{/if}
			<div class="rows" style:height="{rows.length * ROW}px" style:padding-top="{first * ROW}px">
			{#each inView as row (row.type === 'group' ? `g-${row.group.runId}` : `${row.node.runId}-${row.node.nodeKey}`)}
				{#if row.type === 'group'}
					<div class="row group-row">
						<div class="gutter cell" class:shadow={scrolledX} style:width="{gutterW}px">
							<!-- raw-button: the fold control in a group row of the chart's name column -->
							<button
								class="fold"
								class:open={!collapsed.has(row.group.runId)}
								onclick={() => toggleGroup(row.group.runId)}
								aria-expanded={!collapsed.has(row.group.runId)}
								aria-label="{collapsed.has(row.group.runId) ? 'Show' : 'Hide'} the nodes of {row.group.label}"
							>
								<ChevronRightIcon size={13} />
							</button>
							<i style:background={row.group.tone}></i>
							<a href={to(row.group.href)}>{row.group.label}</a>
							<span class="faint">{row.count}</span>
						</div>
					</div>
				{:else}
					{@const n = row.node}
					{@const s = startOf(n)}
					{@const e = endOf(n)}
					<!-- A row of the chart: a click opens its node's details; its tick box selects it. -->
					<div class="row" class:sel={selected.includes(n.nodeKey)} class:opened={opened === n.nodeKey} aria-current={opened === n.nodeKey ? 'true' : undefined} role="button" tabindex="0" onclick={() => onopen(n.nodeKey)} onkeydown={(ev) => (ev.key === 'Enter' || ev.key === ' ') && onopen(n.nodeKey)} title="Show {n.nodeKey}: its details, and the log narrowed to it">
						<span
							class="gutter cell"
							class:shadow={scrolledX}
							style:width="{gutterW}px"
							style:color={n.status === 'failed' ? 'var(--sb-error)' : s == null ? 'var(--sb-text-faint)' : undefined}
							title={n.nodeKey}
						>
							{#if selected.includes(n.nodeKey)}<span class="sel-bar"></span>{/if}
							<input
								type="checkbox"
								class="sb-check tick"
								checked={selected.includes(n.nodeKey)}
								onclick={(ev) => {
									ev.stopPropagation();
									onselect(n.nodeKey);
								}}
								aria-label="Select {n.nodeKey}"
								title="Add to the selection, or take it out"
							/>
							<span class="name" class:excluded={excluded.includes(n.nodeKey)}>{nodeLabel(n.nodeKey)}</span>{#if tag(n)}<span class="mtag">{tag(n)}</span>{/if}
						</span>
						<span class="track">
							{#if s == null || e == null}
								<span class="note">{skipText(n)}</span>
							{:else}
								<span class="bar" class:live={n.status === 'running'} style:--s={s} style:--e={e} style:background={nodeStatusTone[n.status]}></span>
								<!-- A building node's live progress, on its bar. -->
								{@const dur = `${actionOf(n) ? `${actionOf(n)} · ` : ''}${formatSpan(e - s)}${n.status === 'running' ? ` so far${rowsText(n) ? ` · ${rowsText(n)?.replace(/ so far$/, '')}` : ''}` : ''}`}
								<span class="dur" style:--s={s} style:--e={e} class:flip={durFlips(dur, s, e)}>{dur}</span>
							{/if}
						</span>
					</div>
				{/if}
			{/each}
			</div>
		</div>
	</div>
</div>
</div>

<style>
	.gantt {
		/* Figures that tick (durations, counts) keep their width, so a row's text never shifts as they change. */
		font-variant-numeric: tabular-nums;
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	/* The zoom sits on the axis row, so the chart keeps the row a toolbar would take. */
	.gantt-head {
		position: absolute;
		top: 0;
		right: 12px;
		z-index: 40;
		display: flex;
		height: 28px;
		align-items: center;
		gap: 6px;
		padding-left: 8px;
		background: var(--card);
		transform-origin: right center;
		scale: 0.86;
	}
	.zoom {
		display: flex;
		align-items: center;
		border: 1px solid var(--input);
		border-radius: 2px;
	}
	.zoom input {
		width: 84px;
		height: 3px;
		margin: 0 6px;
		appearance: none;
		border-radius: 2px;
		background: var(--border-strong);
	}
	.zoom input::-webkit-slider-thumb {
		width: 11px;
		height: 11px;
		appearance: none;
		border-radius: 50%;
		background: var(--primary);
	}
	.pane {
		position: relative;
		min-height: 0;
		flex: 1;
	}
	.probe {
		position: absolute;
		inset: 0;
		pointer-events: none;
	}
	.scroller {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.content {
		position: relative;
		min-width: 100%;
	}
	.grid {
		position: absolute;
		top: 28px;
		bottom: 0;
		pointer-events: none;
	}
	.grid span {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 1px;
		background: var(--sb-grid);
	}
	.axis {
		position: sticky;
		top: 0;
		z-index: 30;
		display: flex;
		height: 28px;
		border-bottom: 1px solid var(--border);
		background: var(--card);
	}
	.gutter {
		position: sticky;
		left: 0;
		z-index: 20;
		flex-shrink: 0;
		border-right: 1px solid var(--border);
		background: var(--sb-surface-low);
	}
	.gutter.shadow {
		box-shadow: 6px 0 8px -6px rgba(0, 0, 0, 0.55);
	}
	.axis-gutter {
		display: flex;
		align-items: center;
		padding-left: 24px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
		font-weight: 500;
	}
	.axis-track {
		position: relative;
	}
	.axis-track span {
		position: absolute;
		top: 50%;
		transform: translate(-50%, -50%);
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.axis-track span.first {
		padding-left: 6px;
		transform: translateY(-50%);
	}
	.gutter-handle {
		position: absolute;
		top: 0;
		bottom: 0;
		z-index: 40;
		width: 8px;
		margin-left: -4px;
		cursor: col-resize;
	}
	.gutter-handle:hover::after {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 50%;
		width: 1px;
		background: var(--primary);
		content: '';
	}
	/* The overscan rows out of view are neither laid out nor painted; each row's sticky name cell would
	   otherwise be its own compositor layer. */
	.row {
		position: relative;
		display: flex;
		width: 100%;
		height: 32px;
		content-visibility: auto;
		contain-intrinsic-size: auto 32px;
		align-items: center;
		border-bottom: 1px solid color-mix(in srgb, var(--border-subtle) 45%, transparent);
		text-align: left;
	}
	.row[role="button"] {
		cursor: pointer;
	}
	.row[role="button"]:hover,
	.row[role="button"]:hover .gutter,
	.row.sel,
	.row.sel .gutter {
		background: var(--sb-hover);
	}
	/* The node open in the drawer: held, with a primary edge, so the reader sees what the drawer and log show. */
	.row.opened,
	.row.opened .gutter {
		background: color-mix(in srgb, var(--primary) 12%, var(--background));
	}
	.row.opened .gutter {
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.cell {
		display: flex;
		height: 100%;
		align-items: center;
		gap: 6px;
		overflow: hidden;
		padding: 0 12px 0 10px;
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 12px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sel-bar {
		position: absolute;
		top: 3px;
		bottom: 3px;
		left: 0;
		width: 2px;
		background: var(--primary);
	}
	.group-row {
		background: var(--sb-surface-low);
	}
	.group-row .cell {
		font-family: var(--font-sans);
		font-weight: 600;
		color: var(--foreground);
	}
	.fold {
		display: grid;
		width: 16px;
		height: 16px;
		margin-left: -4px;
		place-items: center;
		color: var(--muted-foreground);
	}
	.fold:hover {
		color: var(--foreground);
	}
	.fold :global(svg) {
		transition: transform 0.12s;
	}
	.fold.open :global(svg) {
		transform: rotate(90deg);
	}
	.group-row i {
		width: 7px;
		height: 7px;
		border-radius: 50%;
	}
	.group-row a:hover {
		color: var(--primary);
	}
	.faint {
		color: var(--sb-text-faint);
		font-weight: 400;
	}
	.track {
		position: relative;
		width: var(--track-w);
		height: 100%;
	}
	.bar {
		position: absolute;
		top: 50%;
		left: calc(var(--s) * var(--pps) * 1px);
		width: max(3px, calc((var(--e) - var(--s)) * var(--pps) * 1px));
		height: 16px;
		transform: translateY(-50%);
		border-radius: 2px;
		box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.18);
	}
	/* The worker's preparation: quiet, so the nodes stay the chart's subject. */
	.prep-bar {
		background: var(--sb-text-faint);
		opacity: 0.55;
	}
	/* A running bar's stripes move by transform, which the compositor animates without repainting. */
	.bar.live {
		overflow: hidden;
	}
	.bar.live::after {
		position: absolute;
		inset: 0 0 0 -24px;
		background-image: linear-gradient(90deg, transparent 0 60%, rgba(255, 255, 255, 0.28) 60% 80%, transparent 80%);
		background-size: 24px 100%;
		animation: slide 1.2s linear infinite;
		content: '';
		will-change: transform;
	}
	@keyframes slide {
		to {
			transform: translateX(24px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.bar.live::after {
			animation: none;
		}
	}
	.dur,
	.note {
		position: absolute;
		top: 50%;
		transform: translateY(-50%);
		color: var(--sb-text-faint);
		font-size: 11.5px;
		white-space: nowrap;
	}
	.dur {
		left: calc(var(--e) * var(--pps) * 1px + 8px);
	}
	.dur.flip {
		left: calc(var(--s) * var(--pps) * 1px - 8px);
		transform: translate(-100%, -50%);
	}
	.note {
		left: 8px;
	}
	.name.excluded {
		opacity: 0.55;
		text-decoration: line-through;
	}
	.name:hover {
		color: var(--primary);
		text-decoration: underline;
	}
	.mtag {
		color: var(--sb-text-faint);
		font-family: var(--font-sans);
		font-size: 11px;
	}
	.tick {
		flex: none;
		margin: 0 2px 0 0;
	}
</style>
