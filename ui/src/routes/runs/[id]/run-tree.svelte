<script lang="ts" module>
	/** What the reader changed in the tree: kept with the page, so Back restores it. */
	export type TreeUi = {
		/** Rows opened, and rows closed by hand. */
		open: Set<string>;
		closed: Set<string>;
		search: string;
		/** The time window in seconds from the run's start; a span of 0 is the whole run. */
		v0: number;
		vspan: number;
	};
	export const treeUi = (): TreeUi => ({ open: new Set(), closed: new Set(), search: '', v0: 0, vspan: 0 });
</script>

<script lang="ts">
	// A run's one tree: member jobs, their folders, their nodes. In the Timeline it is the chart's left
	// column, each row with its bar; beside the Graph it is the filter. It opens collapsed and nothing
	// opens by itself: an open folder shows all its nodes, and only the lines in view are drawn. Zoom and
	// pan change two CSS variables, not the rows.
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '$lib/components/ui/button/button.svelte';
	import { untrack } from 'svelte';
	import { axisTicks, formatSpan, formatTick, tickStep } from './utils';
	import { countsText, QUEUED_FOLD, visibleRows, type RowCounts, type RowState, type TreeRow, type VisibleRow } from './utils/run-tree';

	let {
		tree,
		attention,
		origin,
		now,
		live,
		mode = 'timeline',
		ui = $bindable(),
		selectedKeys,
		stateFilter,
		onstate,
		ontick,
		onopennode,
		onopenjob,
		focus = null,
		drawn = null
	}: {
		tree: TreeRow[];
		/** Node keys the default view shows. */
		attention: ReadonlySet<string>;
		/** Ms since the epoch that the axis starts at. */
		origin: number;
		now: number;
		live: boolean;
		mode?: 'timeline' | 'filter';
		/** As a filter: how many nodes the view beside it draws, which its label counts instead of the tree's rows. */
		drawn?: number | null;
		ui: TreeUi;
		/** The node keys the selection holds; null when nothing is selected. */
		selectedKeys: ReadonlySet<string> | null;
		stateFilter: RowState | null;
		onstate: (state: RowState | null) => void;
		/** As a filter, a row's tick box: `all` says whether every node under it is selected already. */
		ontick?: (row: TreeRow, all: boolean) => void;
		onopennode: (key: string) => void;
		/** A job's name opened (true) or closed its branch: its detail follows. */
		onopenjob: (runId: string, show: boolean) => void;
		/** The row open in a drawer, highlighted. */
		focus?: string | null;
	} = $props();

	const ROW = 27;
	const OVERSCAN = 8;

	function toggleOpen(id: string, isOpen: boolean) {
		const open = new Set(ui.open);
		const closed = new Set(ui.closed);
		if (isOpen) (open.delete(id), closed.add(id));
		else (open.add(id), closed.delete(id));
		ui.open = open;
		ui.closed = closed;
	}
	/** Back to the default: every branch closed, no search or state filter, the whole run in view. */
	export function resetView() {
		ui = treeUi();
		onstate(null);
		if (scroller) scroller.scrollTop = 0;
	}

	// ---- the lines, and the few in view ----
	// As a filter the tree stays whole and its ticks narrow the view beside it; as the timeline's column it
	// is the view, so a selection narrows it.
	const ticking = $derived(mode === 'filter' && !!ontick);
	const lines = $derived(visibleRows(tree, { open: ui.open, state: stateFilter, search: ui.search.trim().toLowerCase(), selected: ticking ? null : selectedKeys }));

	// ---- tick boxes: from the selection's keys, counted once per selection ----
	const tickOf = $derived.by(() => {
		const states = new Map<string, 'all' | 'some'>();
		if (!ticking || !selectedKeys) return states;
		const walk = (r: TreeRow): number => {
			const n = r.kind === 'node' ? (selectedKeys.has(r.node!.nodeKey) ? 1 : 0) : r.children.reduce((sum, c) => sum + walk(c), 0);
			if (n) states.set(r.id, n === r.counts.total ? 'all' : 'some');
			return n;
		};
		tree.forEach(walk);
		return states;
	});
	const drawnNodes = $derived(lines.reduce((n, l) => n + (l.kind === 'row' && l.row.kind === 'node' ? 1 : 0), 0));
	const totalNodes = $derived(tree.reduce((n, r) => n + r.counts.total, 0));
	let scroller = $state<HTMLDivElement>();
	let scrollTop = $state(0);
	let viewHeight = $state(400);
	const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
	const last = $derived(Math.min(lines.length, Math.ceil((scrollTop + viewHeight) / ROW) + OVERSCAN));
	const inView = $derived(lines.slice(first, last));
	let frame = 0;
	function onscroll() {
		if (frame) return;
		frame = requestAnimationFrame(() => {
			frame = 0;
			if (scroller) scrollTop = scroller.scrollTop;
		});
	}

	// ---- the time window ----
	const sec = (ms: number | null) => (ms === null ? null : (ms - origin) / 1000);
	const nowSec = $derived((now - origin) / 1000);
	const ends = $derived(Math.max(60, ...tree.map((r) => (r.start === null ? 0 : (sec(r.end) ?? nowSec)))));
	const fullSpan = $derived(ends + Math.max(60, ends * 0.2));
	const span = $derived(ui.vspan || fullSpan);
	let trackWidth = $state(800);
	const step = $derived(tickStep(span, Math.max(2, Math.floor(trackWidth / 110))));
	const ticks = $derived(axisTicks(ui.v0 + span, step).filter((t) => t >= ui.v0));
	function zoom(factor: number, at = ui.v0 + span / 2) {
		const next = Math.min(fullSpan * 1.5, Math.max(10, span / factor));
		ui.v0 = Math.max(0, at - ((at - ui.v0) / span) * next);
		ui.vspan = next;
	}
	function onwheel(e: WheelEvent) {
		if (mode !== 'timeline') return;
		const track = (e.currentTarget as HTMLElement).querySelector('.axis');
		if (!track) return;
		if (e.ctrlKey || e.metaKey) {
			e.preventDefault();
			const r = track.getBoundingClientRect();
			zoom(Math.exp(-e.deltaY / 300), ui.v0 + ((e.clientX - r.left) / r.width) * span);
		} else if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
			e.preventDefault();
			ui.vspan = span;
			ui.v0 = Math.max(0, ui.v0 + (e.deltaX / trackWidth) * span);
		}
	}

	const countsOf = (c: RowCounts) => countsText(c, live);
	function barOf(r: TreeRow): { s: number; e: number; label: string; before: boolean } | null {
		const s = sec(r.start);
		if (s === null) return null;
		const e = sec(r.end) ?? nowSec;
		const length = formatSpan(Math.max(0, e - s));
		// A bar ending in the window's last third has its words before it, where there is room.
		return { s, e, label: r.end === null ? `${length} so far` : length, before: (e - ui.v0) / span > 0.66 };
	}
	/** A running job none of whose nodes has started: its worker is discovering and compiling the project. */
	const preparing = (r: TreeRow) => r.kind === 'job' && r.worst === 'running' && r.counts.running + r.counts.built + r.counts.failed === 0;
	const key = (l: VisibleRow) => (l.kind === 'fold' ? l.id : l.row.id);
</script>

<div class="run-tree" class:filter={mode === 'filter'} data-testid="run-tree" style:--v0={ui.v0} style:--vspan={span}>
	<div class="bar">
		<label class="search">
			<SearchIcon size={13} aria-hidden="true" />
			<input placeholder="Find a job, folder or node" bind:value={ui.search} aria-label="Find a job, folder or node" />
		</label>
		{#if stateFilter}
			<span class="chip" data-testid="tree-state-filter">Only {stateFilter}
				<!-- raw-button: clears the header figure's filter -->
				<button aria-label="Show every state" onclick={() => onstate(null)}><XIcon size={12} /></button>
			</span>
		{/if}
		<span class="faint" data-testid="nodes-drawn">{(drawn ?? drawnNodes).toLocaleString('en')} of {totalNodes.toLocaleString('en')} nodes drawn</span>
		<span class="grow"></span>
		{#if mode === 'timeline'}
			<Button variant="outline" size="icon-sm" aria-label="Zoom out" onclick={() => zoom(1 / 1.5)}><MinusIcon size={14} /></Button>
			<Button variant="outline" size="icon-sm" aria-label="Zoom in" onclick={() => zoom(1.5)}><PlusIcon size={14} /></Button>
		{/if}
		<Button variant="outline" size="sm" onclick={resetView} data-testid="reset-view">Reset view</Button>
	</div>
	<div class="head">
		<span class="name">Job · folder · node</span>
		{#if mode === 'timeline'}
			<div class="axis" bind:clientWidth={trackWidth}>
				{#each ticks as t (t)}<span class="tick" class:first={t === 0} style:--t={t}>{formatTick(t, step)}</span>{/each}
			</div>
		{/if}
	</div>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div class="rows" bind:this={scroller} bind:clientHeight={viewHeight} {onscroll} {onwheel} role="tree" aria-label="Jobs, folders and nodes" tabindex="0">
		<div style:height="{lines.length * ROW}px" class="space">
			<div style:transform="translateY({first * ROW}px)">
				{#each inView as line (key(line))}
					{#if line.kind === 'fold'}
						<!-- The queued jobs, folded into one line until opened. -->
						<div class="line fold s-waiting" role="treeitem" aria-selected="false" aria-level={1} aria-expanded={line.open} data-row={line.id}>
							<div class="name" style:--depth={0}>
								<!-- raw-button: opens or closes the queued jobs -->
								<button class="caret" aria-label={line.open ? 'Close the queued jobs' : 'Open the queued jobs'} onclick={() => toggleOpen(QUEUED_FOLD, line.open)}><ChevronRightIcon size={13} class={line.open ? 'open' : ''} /></button>
								<span class="sb-mark" data-state="waiting"></span>
								<!-- raw-button: opens or closes the queued jobs -->
								<button class="label" onclick={() => toggleOpen(QUEUED_FOLD, line.open)}>{line.jobs} jobs queued</button>
								<span class="counts">{line.nodes.toLocaleString('en')}</span>
							</div>
							{#if mode === 'timeline'}<div class="track"><span class="note waiting">waiting for a slot or their upstream jobs</span></div>{/if}
						</div>
					{:else}
						{@const r = line.row}
						{@const bar = mode === 'timeline' ? barOf(r) : null}
						<div class="line {r.kind} s-{r.worst}" class:focus={focus === r.id} role="treeitem" aria-selected={focus === r.id} aria-level={line.depth + 1} aria-expanded={r.kind === 'node' ? undefined : line.open} data-row={r.id}>
							<div class="name" style:--depth={line.depth}>
								{#if r.kind !== 'node'}
									<!-- raw-button: opens or closes a branch of the tree -->
									<button class="caret" aria-label={line.open ? `Close ${r.label}` : `Open ${r.label}`} onclick={() => toggleOpen(r.id, line.open)}><ChevronRightIcon size={13} class={line.open ? 'open' : ''} /></button>
								{:else}<span class="caret"></span>{/if}
								{#if ticking}{@const tick = tickOf.get(r.id)}<input type="checkbox" checked={tick === 'all'} indeterminate={tick === 'some'} aria-label="Select {r.label}" title="Add to the selection, which narrows the view beside the tree, or take it out" onchange={() => ontick!(r, tick === 'all')} />{/if}
								<span class="sb-mark" data-state={r.worst}></span>
								<!-- raw-button: a node's detail; a job or folder opens or closes, and a job's detail follows -->
								<button class="label" title={r.label} onclick={() => {
										if (r.kind === 'node') return onopennode(r.node!.nodeKey);
										toggleOpen(r.id, line.open);
										if (r.kind === 'job') onopenjob(r.runId, !line.open);
									}}>{r.label}</button>
								{#if r.kind !== 'node'}<span class="counts">{#if r.counts.failed}<b>{r.counts.failed} failed</b> · {/if}{r.counts.total.toLocaleString('en')}</span>{/if}
							</div>
							{#if mode === 'timeline'}
								<div class="track">
									{#if bar}
										<span class="span" style:--s={bar.s} style:--e={bar.e}></span>
										<span class="note" class:before={bar.before} style:--s={bar.s} style:--e={bar.e}>{r.kind === 'node' ? bar.label : [preparing(r) && 'preparing', countsOf(r.counts), bar.label].filter(Boolean).join(' · ')}</span>
									{:else if r.kind === 'node' && attention.has(r.node!.nodeKey) && r.worst === 'waiting'}
										<span class="note waiting">ready · waiting for a free slot</span>
									{:else if r.kind !== 'node'}
										<span class="note waiting">{[r.kind === 'job' && r.worst === 'running' && 'starting', countsOf(r.counts)].filter(Boolean).join(' · ')}</span>
									{/if}
								</div>
							{/if}
						</div>
					{/if}
				{/each}
			</div>
		</div>
		{#if mode === 'timeline'}<span class="now" style:--t={nowSec} aria-hidden="true"></span>{/if}
	</div>
</div>

<style>
	.run-tree {
		/* Figures that tick (durations, counts) keep their width, so a row's text never shifts as they change. */
		font-variant-numeric: tabular-nums;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		font-size: 12.5px;
		--name: 360px;
	}
	.run-tree.filter {
		--name: 100%;
	}
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		padding: 6px 12px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.search {
		display: flex;
		width: 240px;
		align-items: center;
		gap: 6px;
		padding: 3px 8px;
		border: 1px solid var(--border);
		border-radius: 2px;
		color: var(--sb-text-faint);
	}
	.search input {
		min-width: 0;
		flex: 1;
		border: none;
		background: transparent;
		color: var(--foreground);
		outline: none;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 1px 6px;
		border-radius: 999px;
		background: var(--muted);
	}
	.faint {
		color: var(--sb-text-faint);
		font-size: 11.5px;
		white-space: nowrap;
	}
	.grow {
		flex: 1;
	}
	.head,
	.line {
		display: grid;
		grid-template-columns: var(--name) 1fr;
	}
	.filter .head,
	.filter .line {
		grid-template-columns: 1fr;
	}
	.head {
		height: 22px;
		align-items: center;
		border-bottom: 1px solid var(--border-subtle);
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	.head .name {
		padding-left: 12px;
	}
	.axis {
		position: relative;
		height: 100%;
		overflow: hidden;
	}
	.tick {
		position: absolute;
		top: 4px;
		left: calc((var(--t) - var(--v0)) / var(--vspan) * 100%);
		transform: translateX(-50%);
	}
	.tick.first {
		transform: none;
	}
	.rows {
		position: relative;
		min-height: 0;
		flex: 1;
		overflow: auto;
		contain: strict;
	}
	.line {
		height: 27px;
		align-items: center;
		border-bottom: 1px solid var(--border-subtle);
	}
	.line.focus {
		background: color-mix(in srgb, var(--primary) 12%, var(--background));
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.line .name {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 6px;
		padding-left: calc(8px + var(--depth) * 16px);
		padding-right: 10px;
	}
	.caret {
		display: inline-flex;
		width: 14px;
		flex: none;
		color: var(--sb-text-faint);
	}
	.caret :global(.open) {
		transform: rotate(90deg);
	}
	.label {
		min-width: 0;
		overflow: hidden;
		text-align: left;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.node .label {
		font-family: var(--font-mono);
	}
	.job .label {
		font-weight: 500;
	}
	.counts {
		margin-left: auto;
		flex: none;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.counts b {
		color: var(--sb-error);
		font-weight: 500;
	}
	.track {
		position: relative;
		height: 100%;
		overflow: hidden;
	}
	.span {
		position: absolute;
		top: 8px;
		left: calc((var(--s) - var(--v0)) / var(--vspan) * 100%);
		width: max(2px, calc((var(--e) - var(--s)) / var(--vspan) * 100%));
		height: 11px;
		border-radius: 1px;
		background: var(--tone);
	}
	.note {
		position: absolute;
		top: 6px;
		left: calc((var(--e) - var(--v0)) / var(--vspan) * 100% + 6px);
		color: var(--muted-foreground);
		font-size: 11.5px;
		white-space: nowrap;
	}
	.note.before {
		right: calc((1 - (var(--s) - var(--v0)) / var(--vspan)) * 100% + 6px);
		left: auto;
	}
	.note.waiting {
		left: 8px;
		color: var(--sb-text-faint);
	}
	.now {
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc(var(--name) + (var(--t) - var(--v0)) / var(--vspan) * (100% - var(--name)));
		width: 1px;
		background: var(--sb-running);
		opacity: 0.6;
		pointer-events: none;
	}
	/* One token per state, shared with the graph: running stands out, waiting is quiet. */
	.s-failed {
		--tone: var(--sb-error);
	}
	.s-running {
		--tone: var(--sb-running);
	}
	.s-skipped {
		--tone: var(--muted-foreground);
		color: var(--muted-foreground);
	}
	.s-waiting {
		--tone: var(--sb-text-faint);
		color: var(--muted-foreground);
	}
	.s-built {
		--tone: var(--sb-success);
	}
	/* Running is what a reader looks for first: its whole row is tinted, not only its mark. */
	.s-running {
		background: color-mix(in srgb, var(--sb-running) 8%, transparent);
	}
	.s-running.job,
	.s-running.folder {
		box-shadow: inset 2px 0 0 var(--sb-running);
	}
	.s-failed.job,
	.s-failed.folder {
		box-shadow: inset 2px 0 0 var(--sb-error);
	}
</style>
