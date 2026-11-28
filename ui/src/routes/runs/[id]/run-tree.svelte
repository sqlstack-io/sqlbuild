<script lang="ts">
	// MOCK-UP (mock/group-run-ui): a group run's one tree: member jobs, their folders, their nodes. In the
	// Timeline it is the chart's left column, each row with its bar; beside the Graph it is the filter.
	// By default only what needs a look shows: running, failed and ready-but-held nodes; finished folders
	// stay folded, branches with a failure open by themselves, and the rest of a folder's nodes fold into
	// one row. Ticking a row adds `job:x`, `path:<dir>` or the node's name to the selection, which drives
	// the timeline, the graph and the log. A header figure narrows the tree to one state; the search box
	// to names. Reset view returns to the default, zoom and pan included.
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '$lib/components/ui/button/button.svelte';
	import { nodeStatusTone } from '$lib/operate/labels';
	import type { RunEdge, RunNode } from '$lib/api';
	import { onMount, untrack } from 'svelte';
	import { countsText, spanText } from './utils/group-members';
	import { attentionKeys, failureBranches, stateOfNode, stateTone, type RowState, type TreeRow } from './utils/run-tree';

	export type TreeUi = { open: Set<string>; closed: Set<string>; folds: Set<string>; showAll: boolean; search: string; v0: number; vspan: number };

	let {
		tree,
		edges,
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
		focus = null
	}: {
		tree: TreeRow[];
		edges: RunEdge[];
		/** Time zero (ms): the run's start. */
		origin: number;
		now: number;
		live: boolean;
		mode?: 'timeline' | 'filter';
		ui: TreeUi;
		/** The run's nodes the selection holds; null when nothing is selected. */
		selectedKeys: ReadonlySet<string> | null;
		stateFilter: RowState | null;
		onstate: (s: RowState | null) => void;
		/** A row's tick box: `selected` says whether every node under it is in the selection already. */
		ontick: (row: TreeRow, selected: boolean) => void;
		onopennode: (key: string) => void;
		onopenjob: (runId: string) => void;
		/** The row open in the drawer, highlighted. */
		focus?: string | null;
	} = $props();

	const allNodes = $derived(tree.flatMap((r) => r.nodes));
	const attention = $derived(attentionKeys(allNodes, edges, live));
	const sec = (ms: number | null) => (ms == null ? null : (ms - origin) / 1000);
	const nowSec = $derived((now - origin) / 1000);
	const endOf = (r: TreeRow) => (r.start == null ? null : sec(r.end) ?? nowSec);
	const total = $derived(Math.max(60, ...tree.map((r) => endOf(r) ?? 0)));

	// ---- branches with a failure open by themselves, unless closed ----
	const autoOpened = new Set<string>();
	$effect(() => {
		const fresh = [...failureBranches(tree)].filter((id) => !autoOpened.has(id));
		if (!fresh.length) return;
		for (const id of fresh) autoOpened.add(id);
		untrack(() => {
			ui.open = new Set([...ui.open, ...fresh.filter((id) => !ui.closed.has(id))]);
		});
	});
	function toggleOpen(id: string, isOpen: boolean) {
		const open = new Set(ui.open);
		const closed = new Set(ui.closed);
		if (isOpen) {
			open.delete(id);
			closed.add(id);
		} else {
			open.add(id);
			closed.delete(id);
		}
		ui.open = open;
		ui.closed = closed;
	}
	const toggleFold = (id: string) => {
		const folds = new Set(ui.folds);
		if (!folds.delete(id)) folds.add(id);
		ui.folds = folds;
	};
	export function resetView() {
		ui.v0 = 0;
		ui.vspan = 0;
		ui.showAll = false;
		ui.search = '';
		ui.folds = new Set();
		ui.closed = new Set();
		ui.open = failureBranches(tree);
		onstate(null);
		if (scroller) scroller.scrollTop = 0;
	}

	// ---- which rows show ----
	const query = $derived(ui.search.trim().toLowerCase());
	const narrowed = $derived(!!query || !!stateFilter || !!selectedKeys);
	/** A node shows: under a search, a state or a selection, when it matches; otherwise when it needs a look, or every node is asked for. */
	function leafShown(n: RunNode): boolean {
		if (query) return n.nodeKey.toLowerCase().includes(query);
		if (stateFilter) return stateOfNode(n) === stateFilter;
		if (selectedKeys) return selectedKeys.has(n.nodeKey) && (ui.showAll || attention.has(n.nodeKey));
		return ui.showAll || attention.has(n.nodeKey);
	}
	/** Under a search or a state, only branches with a match show; a selection keeps the branches it holds. */
	function branchShown(r: TreeRow): boolean {
		if (query) return r.label.toLowerCase().includes(query) || r.nodes.some((n) => n.nodeKey.toLowerCase().includes(query));
		if (stateFilter) return r.nodes.some((n) => stateOfNode(n) === stateFilter);
		if (selectedKeys) return r.nodes.some((n) => selectedKeys.has(n.nodeKey));
		return true;
	}
	type Line = { row: TreeRow; depth: number; open: boolean } | { fold: TreeRow; depth: number; hidden: RunNode[]; open: boolean };
	const lines = $derived.by((): Line[] => {
		const out: Line[] = [];
		const walk = (r: TreeRow, depth: number) => {
			if (r.kind === 'node') {
				if (leafShown(r.node!)) out.push({ row: r, depth, open: false });
				return;
			}
			if (!branchShown(r)) return;
			// A search or a state filter opens what holds a match; otherwise rows open as left.
			// Show every node opens every folder of an open job, unless one was folded by hand.
			const isOpen = (narrowed && (!!query || !!stateFilter)) || ui.open.has(r.id) || (ui.showAll && r.kind === 'folder' && !ui.closed.has(r.id));
			out.push({ row: r, depth, open: isOpen });
			if (!isOpen) return;
			for (const c of r.children) if (c.kind !== 'node') walk(c, depth + 1);
			const leaves = r.children.filter((c) => c.kind === 'node');
			const foldOpen = ui.folds.has(r.id);
			const shown = leaves.filter((c) => foldOpen || leafShown(c.node!));
			for (const c of shown) out.push({ row: c, depth: depth + 1, open: false });
			const hidden = leaves.filter((c) => !shown.includes(c)).map((c) => c.node!);
			if ((hidden.length || foldOpen) && !query && !stateFilter) out.push({ fold: r, depth: depth + 1, hidden, open: foldOpen });
		};
		for (const r of tree) walk(r, 0);
		return out;
	});
	const drawn = $derived(lines.filter((l) => 'row' in l && l.row.kind === 'node').length);

	// ---- tick boxes ----
	function tickState(r: TreeRow): 'all' | 'some' | 'none' {
		if (!selectedKeys) return 'none';
		const n = r.nodes.filter((x) => selectedKeys.has(x.nodeKey)).length;
		return n === 0 ? 'none' : n === r.nodes.length ? 'all' : 'some';
	}

	// ---- the time window: zoom and pan change --v0 and --vspan only ----
	const fullSpan = $derived(total + Math.max(60, total * 0.22));
	const span = $derived(ui.vspan || fullSpan);
	function zoomAt(factor: number, at = ui.v0 + span / 2) {
		const next = Math.min(fullSpan * 1.5, Math.max(20, span / factor));
		ui.v0 = Math.max(0, at - ((at - ui.v0) / span) * next);
		ui.vspan = next;
	}
	let trackEl = $state<HTMLDivElement>();
	let trackW = $state(800);
	let scroller = $state<HTMLDivElement>();
	onMount(() => {
		const ro = new ResizeObserver(() => trackEl && (trackW = trackEl.clientWidth));
		if (trackEl) ro.observe(trackEl);
		return () => ro.disconnect();
	});
	function onwheel(e: WheelEvent) {
		if (mode !== 'timeline' || !trackEl) return;
		if (e.ctrlKey || e.metaKey) {
			e.preventDefault();
			const r = trackEl.getBoundingClientRect();
			zoomAt(Math.exp(-e.deltaY / 300), ui.v0 + ((e.clientX - r.left) / r.width) * span);
		} else if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
			e.preventDefault();
			ui.v0 = Math.max(0, ui.v0 + (e.deltaX / trackW) * span);
			ui.vspan = span;
		}
	}
	let drag: { x: number; v0: number } | null = null;
	function onpointerdown(e: PointerEvent) {
		if (mode !== 'timeline' || !(e.target as HTMLElement).closest('.track')) return;
		drag = { x: e.clientX, v0: ui.v0 };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onpointermove(e: PointerEvent) {
		if (!drag) return;
		ui.v0 = Math.max(0, drag.v0 - ((e.clientX - drag.x) / trackW) * span);
		ui.vspan = span;
	}
	const STEPS = [5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];
	const step = $derived(STEPS.find((s) => (s / span) * trackW >= 110) ?? 7200);
	const ticks = $derived(Array.from({ length: Math.ceil(span / step) + 1 }, (_, i) => Math.ceil(ui.v0 / step) * step + i * step).filter((t) => t <= ui.v0 + span));
	const tickText = (t: number) => (t < 3600 ? `${Math.floor(t / 60)}:${String(Math.round(t % 60)).padStart(2, '0')}` : `${Math.floor(t / 3600)}h${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}`);

	const nodeText = (n: RunNode) => {
		if (n.status === 'failed') return 'failed';
		if (!n.startedAt) return attention.has(n.nodeKey) ? 'ready · waiting for a free slot' : n.status === 'pending' ? 'waiting' : n.status;
		const ms = (n.endedAt ? Date.parse(n.endedAt) : now) - Date.parse(n.startedAt);
		return `${spanText(ms)}${n.endedAt ? '' : ' so far'}`;
	};
	const foldText = (hidden: RunNode[]) => {
		const by = (s: RowState) => hidden.filter((n) => stateOfNode(n) === s).length;
		const parts = [by('built') && `${by('built').toLocaleString('en')} built`, by('waiting') && `${by('waiting').toLocaleString('en')} waiting`, by('skipped') && `${by('skipped')} skipped`, by('running') && `${by('running')} running`].filter(Boolean);
		return parts.join(' · ') || `${hidden.length} more`;
	};
</script>

<div class="rt" class:filter={mode === 'filter'} data-testid="run-tree" data-mode={mode}>
	<div class="head">
		<label class="search">
			<SearchIcon size={13} />
			<input type="search" placeholder="Find a job, folder or node" bind:value={ui.search} aria-label="Find in the tree" data-testid="tree-search" />
		</label>
		{#if stateFilter}
			<button class="chip" onclick={() => onstate(null)} title="Show every state again" data-testid="state-chip">Only {stateFilter}<XIcon size={12} /></button>
		{/if}
		{#if mode === 'timeline'}
			<label class="toggle" title="Draw every node of the open folders, not only what needs a look">
				<input type="checkbox" class="sb-check" bind:checked={ui.showAll} data-testid="show-every-node" /> Show every node
			</label>
			<span class="faint count" data-testid="drawn-count">{drawn.toLocaleString('en')} of {allNodes.length.toLocaleString('en')} nodes drawn</span>
			<span class="spacer"></span>
			<div class="zoom">
				<Button variant="ghost" size="icon-sm" onclick={() => zoomAt(1 / 1.5)} title="Zoom out" aria-label="Zoom out"><MinusIcon /></Button>
				<Button variant="ghost" size="icon-sm" onclick={() => zoomAt(1.5)} title="Zoom in" aria-label="Zoom in"><PlusIcon /></Button>
			</div>
			<Button size="sm" onclick={resetView} title="Back to the default: what needs a look, failures open, the whole run in view" data-testid="reset-view">Reset view</Button>
		{/if}
	</div>
	{#if mode === 'timeline'}
		<div class="axis">
			<span class="gutter">Job · folder · node</span>
			<div class="track axis-track" style:--v0={ui.v0} style:--vspan={span}>
				{#each ticks as t (t)}<span class="tick" style:--s={t}>{tickText(t)}</span>{/each}
			</div>
		</div>
	{/if}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div class="body sb-scroll" bind:this={scroller} {onwheel} {onpointerdown} {onpointermove} onpointerup={() => (drag = null)} style:--v0={ui.v0} style:--vspan={span}>
		{#if mode === 'timeline'}
			<div class="grid-lines" aria-hidden="true">
				<span class="gutter"></span>
				<div class="track" bind:this={trackEl}>{#each ticks as t (t)}<span class="line" style:--s={t}></span>{/each}{#if live}<span class="now" style:--s={nowSec}></span>{/if}</div>
			</div>
		{/if}
		{#each lines as line ('row' in line ? line.row.id : `fold:${line.fold.id}`)}
			{#if 'row' in line}
				{@const r = line.row}
				{@const t = tickState(r)}
				{@const s = sec(r.start)}
				{@const e = endOf(r)}
				<div class="row {r.kind}" class:open={line.open} class:focus={focus === (r.kind === 'node' ? r.node?.nodeKey : r.runId) && r.kind !== 'folder'} data-failed={r.kind === 'node' && r.worst === 'failed' ? '' : undefined} data-testid="tree-row" data-kind={r.kind}>
					<div class="gutter name" style:--depth={line.depth}>
						{#if r.kind !== 'node'}
							<button class="chev" class:o={line.open} onclick={() => toggleOpen(r.id, line.open)} aria-expanded={line.open} aria-label="{line.open ? 'Fold' : 'Open'} {r.label}"><ChevronRightIcon size={13} /></button>
						{:else}<span class="chev-space"></span>{/if}
						<input
							type="checkbox"
							class="sb-check"
							checked={t === 'all'}
							indeterminate={t === 'some'}
							onclick={(ev) => {
								ev.preventDefault();
								ontick(r, t === 'all');
							}}
							aria-label="Select {r.selector}"
							title="{t === 'all' ? 'Take' : 'Put'} {r.selector} {t === 'all' ? 'out of' : 'into'} the selection"
						/>
						<i class="dot" style:background={r.kind === 'node' ? nodeStatusTone[r.node!.status] : stateTone[r.worst]}></i>
						<button class="label" class:mono={r.kind !== 'folder'} class:bad={r.worst === 'failed'} onclick={() => (r.kind === 'node' ? onopennode(r.node!.nodeKey) : r.kind === 'job' ? onopenjob(r.runId) : toggleOpen(r.id, line.open))} title={r.kind === 'node' ? r.node!.nodeKey : r.kind === 'job' ? `${r.label}: show its details` : r.selector}>{r.label}</button>
						{#if r.kind !== 'node'}
							<span class="n" title="{r.counts.total.toLocaleString('en')} nodes">{#if r.counts.failed}<b class="bad">{r.counts.failed} failed</b> · {/if}{r.counts.total.toLocaleString('en')}</span>
						{/if}
					</div>
					{#if mode === 'timeline'}
						<div class="track">
							{#if s != null && e != null}
								<span class="bar" class:thin={r.kind === 'node'} class:live={r.kind === 'node' ? r.node!.status === 'running' : r.end == null && r.counts.running > 0} style:--s={s} style:--e={e} style:background={r.kind === 'node' ? nodeStatusTone[r.node!.status] : stateTone[r.worst]}></span>
								<span class="label-t" style:--e={e}>{#if r.kind === 'node'}{nodeText(r.node!)}{:else}<b class:bad={r.counts.failed}>{countsText(r.counts, r.end == null)}</b> · {spanText(((r.end ?? now) - (r.start ?? now)))}{r.end == null ? ' so far' : ''}{/if}</span>
							{:else}
								<span class="label-t waiting" style:--e={nowSec}>{r.kind === 'node' ? nodeText(r.node!) : r.run?.status === 'queued' ? 'queued' : 'waiting'}</span>
							{/if}
						</div>
					{/if}
				</div>
			{:else}
				<div class="row foldrow">
					<div class="gutter name" style:--depth={line.depth}>
						<span class="chev-space"></span>
						<button class="label fold" onclick={() => toggleFold(line.fold.id)} aria-expanded={line.open} data-testid="fold-row">{line.open ? 'Show only what needs a look' : foldText(line.hidden)} <span class="chev" class:o={line.open}><ChevronRightIcon size={12} /></span></button>
					</div>
					{#if mode === 'timeline'}<div class="track"></div>{/if}
				</div>
			{/if}
		{:else}
			<p class="empty">{query ? `Nothing named like “${ui.search}”.` : 'Nothing to show.'}</p>
		{/each}
	</div>
</div>

<style>
	.rt {
		--gutter: 380px;
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		font-size: 12.5px;
	}
	.rt.filter {
		--gutter: 100%;
		width: 340px;
		flex: none;
		border-right: 1px solid var(--border-subtle);
		background: var(--sb-surface-low);
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		padding: 5px 12px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.search {
		display: flex;
		width: 240px;
		align-items: center;
		gap: 6px;
		padding: 3px 8px;
		border: 1px solid var(--input);
		border-radius: 2px;
		color: var(--sb-text-faint);
	}
	.filter .search {
		width: 100%;
	}
	.search input {
		width: 100%;
		background: transparent;
		color: var(--foreground);
		outline: none;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 1px 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--primary) 14%, transparent);
		color: var(--foreground);
		font-size: 12px;
	}
	.toggle {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		cursor: pointer;
	}
	.count {
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
	}
	.spacer {
		flex: 1;
	}
	.zoom {
		display: flex;
		border: 1px solid var(--input);
		border-radius: 2px;
	}
	.axis,
	.row,
	.grid-lines {
		display: grid;
		grid-template-columns: var(--gutter) minmax(0, 1fr);
	}
	.filter .row {
		grid-template-columns: 100%;
	}
	.axis {
		height: 24px;
		border-bottom: 1px solid var(--border-subtle);
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	.axis .gutter {
		padding: 4px 12px;
	}
	.track {
		position: relative;
		overflow: hidden;
		margin-right: 16px;
	}
	.axis-track .tick {
		position: absolute;
		top: 5px;
		left: calc((var(--s) - var(--v0)) / var(--vspan) * 100%);
		padding-left: 4px;
		font-variant-numeric: tabular-nums;
	}
	.body {
		position: relative;
		min-height: 0;
		flex: 1;
		overflow-x: hidden;
		overflow-y: auto;
		overflow-anchor: auto;
	}
	.grid-lines {
		position: absolute;
		inset: 0;
		pointer-events: none;
	}
	.grid-lines .line,
	.grid-lines .now {
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc((var(--s) - var(--v0)) / var(--vspan) * 100%);
		width: 1px;
		background: var(--border-subtle);
	}
	.grid-lines .now {
		background: color-mix(in srgb, var(--sb-running) 55%, transparent);
	}
	.row {
		position: relative;
		height: 27px;
		align-items: center;
		border-bottom: 1px solid color-mix(in srgb, var(--border-subtle) 55%, transparent);
	}
	.row .track {
		height: 100%;
		cursor: grab;
	}
	.row.job {
		height: 32px;
		background: var(--card);
	}
	.row.job.open,
	.row.folder.open {
		background: color-mix(in srgb, var(--sb-surface-low) 70%, var(--card));
	}
	.row:hover {
		background: var(--accent);
	}
	.row.focus {
		box-shadow: inset 2px 0 0 var(--primary);
		background: color-mix(in srgb, var(--primary) 9%, transparent);
	}
	.gutter {
		overflow: hidden;
		white-space: nowrap;
	}
	.name {
		display: flex;
		height: 100%;
		align-items: center;
		gap: 6px;
		padding: 0 10px 0 calc(8px + var(--depth) * 16px);
	}
	.label {
		overflow: hidden;
		min-width: 0;
		color: var(--foreground);
		text-align: left;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.label:hover {
		color: var(--primary);
	}
	.mono {
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
	}
	.job .label {
		font-weight: 500;
	}
	.folder .label {
		color: var(--muted-foreground);
	}
	.label.fold {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.bad,
	.label.bad {
		color: var(--sb-error);
	}
	.n {
		margin-left: auto;
		color: var(--sb-text-faint);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.n b {
		font-weight: 500;
	}
	.chev,
	.chev-space {
		display: inline-flex;
		width: 14px;
		flex: none;
		color: var(--sb-text-faint);
		transition: transform 0.12s;
	}
	.chev.o {
		transform: rotate(90deg);
	}
	.dot {
		width: 8px;
		height: 8px;
		flex: none;
		border-radius: 50%;
	}
	.bar {
		position: absolute;
		top: 50%;
		left: calc((var(--s) - var(--v0)) / var(--vspan) * 100%);
		width: max(3px, calc((var(--e) - var(--s)) / var(--vspan) * 100%));
		height: 12px;
		border-radius: 2px;
		opacity: 0.82;
		transform: translateY(-50%);
	}
	.bar.thin {
		height: 8px;
	}
	.bar.live {
		opacity: 1;
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--sb-running) 40%, transparent);
	}
	.label-t {
		position: absolute;
		top: 50%;
		left: min(calc((var(--e) - var(--v0)) / var(--vspan) * 100% + 8px), calc(100% - var(--label-w, 220px)));
		padding: 0 4px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--card) 88%, transparent);
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
		transform: translateY(-50%);
	}
	.row.job .label-t,
	.row.folder .label-t {
		--label-w: 340px;
	}
	.label-t b {
		color: var(--foreground);
		font-weight: 500;
	}
	.label-t b.bad {
		color: var(--sb-error);
	}
	.label-t.waiting {
		left: 8px;
		color: var(--sb-text-faint);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.empty {
		padding: 16px;
		color: var(--sb-text-faint);
	}
</style>
