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
	import { nodeActionLabel, nodeWaitTechnical, shortRunId, waitText } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import Button from '$lib/components/ui/button/button.svelte';
	import { untrack } from 'svelte';
	import { axisTicks, formatSpan, formatTick, memberVersionTag, rowsText, tickStep } from './utils';
	import { formatStamp } from '$lib/format/time';
	import { attemptFailure } from '$lib/run/failure';
	import { countsText, NEXT_FOLD, ROW_STATES, QUEUED_FOLD, queueNote, queueParts, timesOf, UPSTREAM_FOLD, visibleRows, type QueueFold, type RowCounts, type RowState, type TreeRow, type VisibleRow } from './utils/run-tree';
	import type { NodeWait, Run, RunNode } from '$lib/api';
	import type { PreparingSpan } from './utils/preparing';
	import type { QueuedJob } from './utils/members';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import { clock, groupTiming, timingLines } from './utils/run-timing';
	import { groupedCount } from '$lib/format/plural';
	import { splitMiddle } from '$lib/list/choice';
	import { browser } from '$app/environment';

	let {
		tree,
		attention,
		origin,
		now,
		live,
		done = 'built',
		mode = 'timeline',
		ui = $bindable(),
		selectedKeys,
		stateFilter,
		onstate,
		runSelectors = [],
		onselector,
		ontick,
		onopennode,
		onopenjob,
		onreset,
		focus = null,
		baseVersion = null,
		publishedAt = () => null,
		marks = [],
		blockers = new Map(),
		queued = null,
		picked = false,
		preparing: prep = null,
		excluded = new Set(),
		note
	}: {
		tree: TreeRow[];
		/** Node keys the default view shows. */
		attention: ReadonlySet<string>;
		/** Ms since the epoch that the axis starts at. */
		origin: number;
		now: number;
		live: boolean;
		/** What a node that succeeded is called in the counts: `built`, or `done` for a clone or janitor run. */
		done?: string;
		mode?: 'timeline' | 'filter';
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
		/** Reset view also resets the view beside the tree. */
		onreset?: () => void;
		/** The row open in a drawer, highlighted. */
		focus?: string | null;
		/** The version a group run's jobs started from, which a job's tag is compared with. */
		baseVersion?: number | null;
		/** When a version was published, once read. */
		publishedAt?: (generation: number | null) => string | null;
		/** Moments to mark on the timeline, in ms since the epoch: a version published while the run went. */
		marks?: { label: string; at: number; title: string }[];
		/** Why each blocked job was held back, by run ID: the job and the node that failed upstream. */
		blockers?: ReadonlyMap<string, string>;
		/** What holds back each queued job, by run ID; null while unread. */
		queued?: ReadonlyMap<string, QueuedJob> | null;
		/** The tree holds only the jobs a header figure picked: none of them fold away. */
		picked?: boolean;
		/** A single job's run: its worker's preparation before its first node, drawn as the timeline's first line. */
		preparing?: PreparingSpan | null;
		/** Nodes the selection leaves out (`--exclude`): struck through, faintly. */
		excluded?: ReadonlySet<string>;
		/** What a node with no bar says in its place, such as why it was skipped; without it such a node says nothing. */
		note?: (n: RunNode) => string;
		/** Prototype: this run's own selectors (`failed:<id>`…) offered under the Find box, added to the selection when picked. */
		runSelectors?: { text: string; label: string }[];
		onselector?: (text: string) => void;
	} = $props();

	const ROW = 27;
	/** A group run's tree starts at its jobs; a single job's run at its folders. */
	const hasJobs = $derived(tree.some((r) => r.kind === 'job'));

	// ---- prototype: suggestions under the Find box ----
	let suggesting = $state(false);
	let suggestAt = $state({ x: 0, y: 0 });
	function openSuggest(e: FocusEvent) {
		const r = (e.currentTarget as HTMLElement).closest('label')!.getBoundingClientRect();
		suggestAt = { x: r.left, y: r.bottom + 4 };
		suggesting = true;
	}
	const stateCounts = $derived.by(() => {
		const out = new Map<RowState, number>();
		for (const r of tree) for (const s of ROW_STATES) if (r.counts[s]) out.set(s, (out.get(s) ?? 0) + r.counts[s]);
		return [...out].filter(([s]) => live || s !== 'waiting');
	});
	const branchNames = $derived.by(() => {
		const q = ui.search.trim().toLowerCase();
		const out: { label: string; kind: string; total: number }[] = [];
		const walk = (r: TreeRow) => {
			if (r.kind === 'node') return;
			if (!q || r.label.toLowerCase().includes(q)) out.push({ label: r.label, kind: r.kind, total: r.counts.total });
			r.children.forEach(walk);
		};
		tree.forEach(walk);
		return out.slice(0, 6);
	});
	const STATE_WORD: Record<RowState, string> = { running: 'running', failed: 'failed', not_run: 'not run', skipped: 'skipped', waiting: 'waiting', built: 'built' };
	const OVERSCAN = 8;

	/** The scheduler's write-claim waits by node row ID: the run holding the claim (null for a run elsewhere) and its job. */
	const claims = $derived(new Map<string, NodeWait>(tree.flatMap((job) => (job.run?.waitingFor ?? []).map((w) => [`n:${job.runId}:${w.nodeKey}`, w] as const))));
	/** Each job run's job, to name a claim's holder in this run when the server doesn't. */
	const jobNames = $derived(new Map(tree.map((job) => [job.runId, job.label])));

	// ---- the name column: dragged wider or narrower, remembered per browser ----
	const NAME_KEY = 'sqlbuild.run.treeName';
	const NAME_DEFAULT = 360;
	let treeBox = $state<DOMRectReadOnly>();
	let nameWant = $state((browser && Number(localStorage.getItem(NAME_KEY))) || NAME_DEFAULT);
	/** From 200 px to 720 px or half the tree, whichever is less. */
	const nameMax = $derived(Math.max(200, Math.min(720, (treeBox?.width ?? 2 * NAME_DEFAULT) / 2)));
	const nameW = $derived(Math.round(Math.min(nameMax, Math.max(200, nameWant))));
	let dragFrom: { x: number; w: number } | null = null;
	function setName(w: number) {
		nameWant = Math.min(nameMax, Math.max(200, w));
		localStorage.setItem(NAME_KEY, String(Math.round(nameWant)));
	}
	function onresize(e: KeyboardEvent) {
		const step = e.shiftKey ? 64 : 16;
		if (e.key === 'ArrowLeft') setName(nameW - step);
		else if (e.key === 'ArrowRight') setName(nameW + step);
		else return;
		e.preventDefault();
	}

	function toggleOpen(id: string, isOpen: boolean) {
		const open = new Set(ui.open);
		const closed = new Set(ui.closed);
		if (isOpen) (open.delete(id), closed.add(id));
		else (open.add(id), closed.delete(id));
		ui.open = open;
		ui.closed = closed;
	}
	/** A click on a line, outside its own buttons and tick box, does the line's action. */
	function onrow(e: MouseEvent, act: () => void) {
		if ((e.target as Element).closest('button, input, a, label')) return;
		act();
	}

	/** Back to the default: every branch closed, no search or state filter, the whole run in view. */
	export function resetView() {
		ui = treeUi();
		onstate(null);
		onreset?.();
		if (scroller) scroller.scrollTop = 0;
	}

	// ---- the lines, and the few in view ----
	// With tick boxes the tree stays whole: as a filter its ticks narrow the view beside it, and a single job's
	// timeline keeps every node as its flat list did. A group run's timeline, without them, narrows to a selection.
	const ticking = $derived(!!ontick);
	// ---- the jobs' order, held while the reader points at the rows or has focus in them ----
	// A live run re-sorts its jobs (running first), which would move a row from under the pointer just as
	// it is clicked. Their counts and bars stay live; only the order waits, until a second after they leave.
	// A mouse leaves when it moves off the rows or out of the window: rows that move from under a still
	// mouse, as when a click opens a panel that narrows the page, leave the reader where they were.
	const LET_GO_MS = 1000;
	let held = $state<string[] | null>(null);
	let pointing = false;
	let focused = false;
	let release = 0;
	function hold() {
		clearTimeout(release);
		if (!held) held = tree.map((r) => r.id);
	}
	function letGo() {
		clearTimeout(release);
		release = window.setTimeout(() => {
			if (!pointing && !focused) held = null;
		}, LET_GO_MS);
	}
	function leave() {
		pointing = false;
		letGo();
	}
	$effect(() => () => clearTimeout(release));
	/** The jobs in the order shown: the run's, or as they stood when held, jobs new since then last. */
	const ordered = $derived.by(() => {
		if (!held) return tree;
		const at = new Map(held.map((id, i) => [id, i]));
		return [...tree].sort((a, b) => (at.get(a.id) ?? Infinity) - (at.get(b.id) ?? Infinity));
	});
	const lines = $derived(visibleRows(ordered, { open: ui.open, closed: ui.closed, state: stateFilter, search: ui.search.trim().toLowerCase(), selected: ticking ? null : selectedKeys, queued, picked }));
	// A new state or search opens everything it matches again, rows closed under the last one too.
	// svelte-ignore state_referenced_locally
	let narrowing = `${stateFilter}|${ui.search.trim()}`;
	$effect(() => {
		const now = `${stateFilter}|${ui.search.trim()}`;
		if (now === narrowing) return;
		narrowing = now;
		if (ui.closed.size) untrack(() => (ui.closed = new Set()));
	});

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
	let scroller = $state<HTMLDivElement>();
	let scrollTop = $state(0);
	// Sizes come from a resize observer once the rows are laid out, never read while the page builds:
	// reading one there lays the whole page out before its first paint.
	let rowsBox = $state<DOMRectReadOnly>();
	const viewHeight = $derived(rowsBox?.height ?? 400);
	/** The Preparing line's height above the rows, in the timeline of a single job's run. */
	const prepTop = $derived(mode === 'timeline' && prep ? ROW : 0);
	const first = $derived(Math.max(0, Math.floor((scrollTop - prepTop) / ROW) - OVERSCAN));
	const last = $derived(Math.min(lines.length, Math.ceil((scrollTop - prepTop + viewHeight) / ROW) + OVERSCAN));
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
	const ends = $derived(Math.max(60, prep ? sec(prep.end)! : 0, ...tree.map((r) => (r.start === null ? 0 : (sec(r.end) ?? nowSec)))));
	const fullSpan = $derived(ends + Math.max(60, ends * 0.2));
	const span = $derived(ui.vspan || fullSpan);
	let axisBox = $state<DOMRectReadOnly>();
	const trackWidth = $derived(axisBox?.width ?? 800);
	const step = $derived(tickStep(span, Math.max(2, Math.floor(trackWidth / 110))));
	/** A label is centred on its tick, so one within half a label of either end would be cut in half there;
	 * only 0 is drawn from its tick rightwards. */
	const ticks = $derived(
		axisTicks(ui.v0 + span, step).filter((t) => {
			const x = ((t - ui.v0) / span) * trackWidth;
			return t === 0 ? t >= ui.v0 : x >= 20 && x <= trackWidth - 20;
		})
	);
	/** Only the versions published inside the window: one zoomed past would be drawn over the names. */
	const shownMarks = $derived(marks.filter((m) => sec(m.at)! >= ui.v0 && sec(m.at)! <= ui.v0 + span));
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

	const countsOf = (c: RowCounts) => countsText(c, live, done);
	/** About how wide a character of a bar's words is, in pixels. */
	const CHAR_PX = 6.5;
	/** A finished row's words: the clock no longer changes them, so a tick doesn't work them out again. */
	const finishedWords = new WeakMap<TreeRow, { label: string; title: string }>();
	/** A row's bar: a node's from its start to its end; a job's or folder's as its nodes' busy stretches, joined by a faint line across the gaps. */
	function barOf(r: TreeRow): { s: number; e: number; label: string; title: string; before: boolean; room: number; segments: [number, number][] | null } | null {
		const s = sec(r.start);
		if (s === null) return null;
		const e = sec(r.end) ?? nowSec;
		// A job's or folder's number is its nodes' work summed; the span is only in its bar and tooltip.
		const timing = r.kind === 'node' ? null : groupTiming(timesOf(r), now, [origin + ui.v0 * 1000, origin + (ui.v0 + span) * 1000], (2 / trackWidth) * span * 1000);
		let words = r.end === null ? undefined : finishedWords.get(r);
		if (!words) {
			// A job still preparing has no node work yet: its time since its worker started.
			const length = formatSpan(Math.max(0, timing && timing.start !== null ? timing.work / 1000 : e - s));
			// A building node's rows so far ride on its bar.
			const rows = r.node?.status === 'running' ? rowsText(r.node) : null;
			const time = r.end === null ? `${length} so far${rows ? ` · ${rows.replace(/ so far$/, '')}` : ''}` : length;
			const action = r.node?.action ? nodeActionLabel[r.node.action] : null;
			const lead = (r.kind === 'node' ? [action] : [r.run && attemptFailure(r.run), r.kind === 'job' && blockers.get(r.runId), preparing(r) && 'preparing', countsOf(r.counts)]).filter(Boolean).join(' · ');
			const label = [lead, time].filter(Boolean).join(' · ');
			// A tooltip whose text changes while it shows flashes, so an unfinished row's leaves out the ticking time its words show.
			const title = r.end === null ? [lead, `started ${clock((timing?.start ?? r.start!) - origin)}`].filter(Boolean).join('\n') : timing ? [label, ...timingLines(timing, origin)].join('\n') : label;
			words = { label, title };
			if (r.end !== null) finishedWords.set(r, words);
		}
		// The words go after the bar where they fit, else before it, else on the side with more room, cut short there.
		const after = (1 - (e - ui.v0) / span) * trackWidth - 6;
		const ahead = ((s - ui.v0) / span) * trackWidth - 6;
		const need = words.label.length * CHAR_PX;
		const before = after < need && (ahead >= need || ahead > after);
		// A job with no node work yet, such as one still preparing, keeps a plain bar from its worker's start.
		let segments: [number, number][] | null = null;
		if (timing && timing.start !== null) {
			segments = [];
			for (const [a, b] of timing.segments) segments.push([(a - origin) / 1000, (b - origin) / 1000]);
		}
		return { s, e, label: words.label, title: words.title, before, room: Math.max(0, before ? ahead : after), segments };
	}
	/** A running job none of whose nodes has started: its worker is discovering and compiling the project. */
	const preparing = (r: TreeRow) => r.kind === 'job' && r.worst === 'running' && r.counts.running + r.counts.built + r.counts.failed === 0;
	const key = (l: VisibleRow) => (l.kind === 'fold' ? l.id : l.row.id);
	/** Each fold's name and, in the timeline, why its jobs wait. */
	const FOLDS: Record<QueueFold, { label: (jobs: number) => string; why: string }> = {
		[QUEUED_FOLD]: { label: (jobs) => `${jobs} jobs queued`, why: 'waiting for a slot or their upstream jobs' },
		[NEXT_FOLD]: { label: (jobs) => `Next to start (${jobs})`, why: 'no upstream job holds these back; a row says what else does' },
		[UPSTREAM_FOLD]: { label: (jobs) => `Waiting on upstream jobs (${jobs})`, why: 'each starts once the jobs it reads from have finished' }
	};
	/** How many of this group run's jobs hold a worker now, while it runs; null for a run without jobs. The location's worker limit isn't reported. */
	const workers = $derived(live && tree.some((r) => r.kind === 'job') ? tree.filter((r) => r.kind === 'job' && (r.run?.status === 'running' || r.run?.status === 'launched' || r.run?.status === 'unresponsive')).length : null);
	/** A retry's last attempt, from its start to its end, then its wait in the queue until now. */
	function retryBar(q: QueuedJob, run: NonNullable<TreeRow['run']>) {
		const prior = q.retry!.prior;
		const queuedAt = sec(Date.parse(run.queuedAt))!;
		const from = prior.startedAt ? sec(Date.parse(prior.startedAt)) : null;
		const to = prior.endedAt ? sec(Date.parse(prior.endedAt))! : queuedAt;
		const failed = `Attempt ${prior.memberAttempt ?? 1} failed${prior.endedAt ? ` at ${formatStamp(prior.endedAt)}` : ''}`;
		return { from, to, queuedAt, failed, queued: [`Retry queued ${formatStamp(run.queuedAt)}`, ...q.waits.map(waitText)].join(' · '), room: Math.max(0, (1 - (nowSec - ui.v0) / span) * trackWidth - 6) };
	}
</script>

<svelte:window onpointermove={(e) => pointing && e.pointerType === 'mouse' && !scroller?.contains(e.target as Node) && leave()} />
<svelte:document onpointerout={(e) => pointing && e.pointerType === 'mouse' && !e.relatedTarget && leave()} />

<!-- A ready job's place and what holds it back, each run it names a link. -->
{#snippet queueLine(q: QueuedJob, run: Run)}{#each queueParts(q, run, now) as part, i (i)}{#if part.href}<a href={to(part.href)}>{part.text}</a>{:else}{part.text}{/if}{/each}{/snippet}

<div class="run-tree" class:filter={mode === 'filter'} data-testid="run-tree" style:--v0={ui.v0} style:--vspan={span} style:--name={mode === 'timeline' ? `${nameW}px` : undefined} bind:contentRect={treeBox}>
	<div class="bar">
		<label class="search">
			<SearchIcon size={13} aria-hidden="true" />
			<input placeholder={hasJobs ? 'Find a job, folder or node' : 'Find a folder or node'} bind:value={ui.search} aria-label={hasJobs ? 'Find a job, folder or node' : 'Find a folder or node'} onfocus={openSuggest} onblur={() => setTimeout(() => (suggesting = false), 150)} onkeydown={(e) => e.key === 'Escape' && (suggesting = false)} />
			{#if suggesting}
				<div class="suggest" style="left: {suggestAt.x}px; top: {suggestAt.y}px; max-height: calc(100vh - {suggestAt.y}px - 12px)" role="listbox" aria-label="Suggestions" data-testid="find-suggestions">
					{#if branchNames.length}
						<div class="sg-head">{hasJobs ? 'Jobs and folders' : 'Folders'}</div>
						{#each branchNames as b (b.kind + b.label)}
							<button role="option" aria-selected="false" onmousedown={(e) => (e.preventDefault(), (ui.search = b.label))}><span>{b.label}</span><small>{b.kind} · {b.total}</small></button>
						{/each}
					{/if}
					{#if stateCounts.length}
						<div class="sg-head">Only nodes that are</div>
						{#each stateCounts as [st, n] (st)}
							<button role="option" aria-selected={stateFilter === st} onmousedown={(e) => (e.preventDefault(), onstate(stateFilter === st ? null : st))}><span class="dot s-{st}"></span><span>{STATE_WORD[st]}</span><small>{n}</small></button>
						{/each}
					{/if}
					{#if runSelectors.length && onselector}
						<div class="sg-head">Select from this run</div>
						{#each runSelectors as r (r.text)}
							<button role="option" aria-selected="false" onmousedown={(e) => (e.preventDefault(), onselector(r.text))}><code>{r.text.replace(/:[0-9a-z-]+$/i, ':this run')}</code><small>{r.label}</small></button>
						{/each}
					{/if}
				</div>
			{/if}
		</label>
		{#if stateFilter}
			<span class="chip" data-testid="tree-state-filter">Only {stateFilter}
				<!-- raw-button: clears the header figure's filter -->
				<button aria-label="Show every state" onclick={() => onstate(null)}><XIcon size={12} /></button>
			</span>
		{/if}
		<span class="grow"></span>
		{#if workers !== null}<span class="workers" data-testid="worker-strip" title="Workers this run's jobs hold now; the location's worker limit isn't reported">Workers: {workers} running</span>{/if}
		{#if mode === 'timeline'}
			<Button variant="outline" size="icon-sm" aria-label="Zoom out" onclick={() => zoom(1 / 1.5)}><MinusIcon size={14} /></Button>
			<Button variant="outline" size="icon-sm" aria-label="Zoom in" onclick={() => zoom(1.5)}><PlusIcon size={14} /></Button>
		{/if}
		<Button variant="outline" size="sm" onclick={resetView} data-testid="reset-view">Reset view</Button>
	</div>
	<div class="head">
		<span class="name">{hasJobs ? 'Job · folder · node' : 'Folder · node'}</span>
		{#if mode === 'timeline'}
			<!-- The name column's edge, in the header: drag it, or use the arrow keys, to widen or narrow every name. -->
			<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
			<div
				class="resize"
				role="separator"
				aria-orientation="vertical"
				aria-label="Name column width"
				aria-valuemin={200}
				aria-valuemax={Math.round(nameMax)}
				aria-valuenow={nameW}
				tabindex="0"
				data-testid="name-resize"
				onkeydown={onresize}
				onpointerdown={(e) => {
					if (e.button !== 0) return;
					e.currentTarget.setPointerCapture(e.pointerId);
					dragFrom = { x: e.clientX, w: nameW };
				}}
				onpointermove={(e) => dragFrom && setName(dragFrom.w + e.clientX - dragFrom.x)}
				onpointerup={() => (dragFrom = null)}
				onpointercancel={() => (dragFrom = null)}
				onlostpointercapture={() => (dragFrom = null)}
			></div>
			<div class="axis" bind:contentRect={axisBox}>
				{#each ticks as t (t)}<span class="tick" class:first={t === 0} style:--t={t}>{formatTick(t, step)}</span>{/each}
				{#each shownMarks as m (m.label)}<span class="mark-label" style:--t={sec(m.at)} title={m.title} data-testid="publish-marker">{m.label}</span>{/each}
			</div>
		{/if}
	</div>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		class="rows"
		class:picking={tickOf.size > 0}
		bind:this={scroller}
		bind:contentRect={rowsBox}
		{onscroll}
		{onwheel}
		onpointerenter={() => ((pointing = true), hold())}
		onpointerleave={(e) => e.pointerType !== 'mouse' && leave()}
		onfocusin={(e) => {
			// Keyboard focus holds the order; a click leaves focus on what it clicked, which must not.
			if (!(e.target as Element).matches(':focus-visible')) return;
			focused = true;
			hold();
		}}
		onfocusout={(e) => {
			if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
			focused = false;
			letGo();
		}}
		data-held={held ? '' : undefined}
		role="tree"
		aria-label={hasJobs ? 'Jobs, folders and nodes' : 'Folders and nodes'}
		tabindex="0">
		<div style:height="{prepTop + lines.length * ROW}px" class="space">
			{#if prepTop && prep}
				{@const s = sec(prep.start)!}
				{@const e = sec(prep.end)!}
				<!-- The worker's start, compile, connection and plan before its first node runs: each timed step a segment
				     over the bar, so the plain bar left between them is time no step reported. Its steps are in the log too. -->
				<div class="line prep" data-testid="tree-preparing" title={prep.steps.length ? prep.steps.join('\n') : 'Starting the worker, compiling and planning'}>
					<div class="name" style:--depth={0}><span class="caret"></span><span class="label">Preparing</span></div>
					<div class="track">
						<span class="span prep-bar" style:--s={s} style:--e={e}></span>
						{#each prep.timed as step, i (i)}{#if step.start < prep.end}<span class="span prep-step" data-testid="prep-step" style:--s={sec(step.start)} style:--e={sec(Math.min(step.end, prep.end))} title={step.label}></span>{/if}{/each}
						<span class="note" style:--s={s} style:--e={e}>{formatSpan(e - s)}{prep.live ? ' so far' : ''}</span>
					</div>
				</div>
			{/if}
			<div style:transform="translateY({first * ROW}px)">
				{#each inView as line (key(line))}
					{#if line.kind === 'fold'}
						{@const label = FOLDS[line.id].label(line.jobs)}
						<!-- Queued jobs, folded into one line until opened: all of them, or those ready and those waiting on upstream jobs. -->
						<!-- A click anywhere on the line opens or closes it; its caret is the keyboard's way. -->
						<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
						<div class="line fold s-waiting" role="treeitem" aria-selected="false" aria-level={1} aria-expanded={line.open} data-row={line.id} onclick={(e) => onrow(e, () => toggleOpen(line.id, line.open))}>
							<div class="name" style:--depth={0}>
								<!-- raw-button: opens or closes the folded jobs -->
								<button class="caret" aria-label={line.open ? `Close ${label}` : `Open ${label}`} onclick={() => toggleOpen(line.id, line.open)}><ChevronRightIcon size={13} class={line.open ? 'open' : ''} /></button>
								<span class="sb-mark" data-state="waiting"></span>
								<span class="label">{label}</span>
								<span class="counts"><span class="total">{groupedCount(line.nodes)}</span></span>
							</div>
							{#if mode === 'timeline'}<div class="track"><span class="note waiting">{FOLDS[line.id].why}</span></div>{/if}
						</div>
					{:else}
						{@const r = line.row}
						{@const parts = splitMiddle(r.label)}
						{@const q = r.kind === 'job' ? queued?.get(r.runId) : undefined}
						{@const bar = mode === 'timeline' && !q?.retry ? barOf(r) : null}
						<!-- A click anywhere on a job's or folder's line opens or closes it, and on a node's line opens its
						     detail; the caret and the name are the keyboard's way. -->
						<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
						<div class="line {r.kind} s-{r.worst}" class:warn={r.node?.status === 'warn'} class:focus={focus === r.id} class:ticked={tickOf.get(r.id) === 'all'} role="treeitem" aria-selected={focus === r.id} aria-level={line.depth + 1} aria-expanded={r.kind === 'node' ? undefined : line.open} data-row={r.id} onclick={(e) => onrow(e, () => (r.kind === 'node' ? onopennode(r.node!.nodeKey) : toggleOpen(r.id, line.open)))}>
							<div class="name" style:--depth={line.depth}>
								{#if r.kind !== 'node'}
									<!-- raw-button: opens or closes a branch of the tree -->
									<button class="caret" aria-label={line.open ? `Close ${r.label}` : `Open ${r.label}`} onclick={() => toggleOpen(r.id, line.open)}><ChevronRightIcon size={13} class={line.open ? 'open' : ''} /></button>
								{:else}<span class="caret"></span>{/if}
								{#if ticking}{@const tick = tickOf.get(r.id)}
									<!-- The status mark, and in its place the tick box on hover, focus, or once anything is ticked; the
									     whole 24 px square ticks, so a tap on the mark works without hover. -->
									<label class="pick" title={mode === 'filter' ? 'Add to the selection, which narrows the view beside the tree, or take it out (Ctrl/⌘-click a row; Shift-click for a range)' : 'Add to the selection, or take it out (Ctrl/⌘-click a row; Shift-click for a range)'}
										><input type="checkbox" class="sb-check" checked={tick === 'all'} indeterminate={tick === 'some'} aria-label="Select {r.label}" onchange={() => ontick!(r, tick === 'all')} /><span class="sb-mark" data-state={r.worst}></span></label>
								{:else}<span class="sb-mark" data-state={r.worst}></span>{/if}
								{#if r.kind === 'folder'}
									<span class="label" title={r.label}><span class="lhead">{parts.head}</span>{#if parts.tail}<span class="ltail">{parts.tail}</span>{/if}</span>
								{:else}
									<!-- raw-button: a node's or a job's detail, in the panel beside the page; a job also opens -->
									<button class="label link" title={r.kind === 'job' ? `${r.label}: show its detail` : r.label} onclick={() => {
											if (r.kind === 'node') return onopennode(r.node!.nodeKey);
											const showing = focus === r.id;
											if (!showing && !line.open) toggleOpen(r.id, false);
											onopenjob(r.runId, !showing);
										}}
										class:excluded={r.kind === 'node' && excluded.has(r.node!.nodeKey)}><span class="lhead">{parts.head}</span>{#if parts.tail}<span class="ltail">{parts.tail}</span>{/if}</button>
									{@const version = r.kind === 'job' && r.run ? memberVersionTag(r.run, baseVersion) : null}
									{#if r.kind === 'job' && r.run?.staleReads.length}{@const s = r.run.staleReads}<span class="stale" data-testid="stale-mark" title="Read {s.length === 1 ? 'a node' : `${s.length} nodes`} built earlier in this run on an older version and changed since; open the job for which"><TriangleAlertIcon size={12} /></span>{/if}
									{#if version}{@const at = publishedAt(r.run!.snapshotGeneration)}<span class="version" title="Started on {version}{at ? `, published ${formatStamp(at)}` : ''}; the run's jobs started on v{baseVersion}">{version}</span>{/if}
									{#if q?.retry}<span class="retry" data-testid="retry-mark" title="Retries attempt {q.retry.prior.memberAttempt ?? 1}: {queueNote(q, r.run!, now)}"><RotateCwIcon size={11} />retry</span>{/if}
								{/if}
								{#if r.kind !== 'node'}<span class="counts"><!-- The timeline says why beside the job's bar; this narrow column says "blocked" where "N failed" goes, and why on hover. -->{#if mode === 'filter' && r.kind === 'job' && blockers.get(r.runId)}<span class="blocked" title={blockers.get(r.runId)}>blocked</span>{/if}{#if r.counts.failed}<b>{r.counts.failed} failed</b>{/if}<span class="total">{groupedCount(r.counts.total)}</span></span>{/if}
							</div>
							{#if mode === 'timeline'}
								<div class="track">
									{#if q?.retry}
										{@const rb = retryBar(q, r.run!)}
										{#if rb.from !== null}<span class="span attempt-failed" style:--s={rb.from} style:--e={rb.to} title={rb.failed}></span>{/if}
										<span class="span queued-wait" style:--s={rb.queuedAt} style:--e={nowSec} title={rb.queued}></span>
										<span class="note" style:--s={rb.queuedAt} style:--e={nowSec} style:max-width="{rb.room}px" title={rb.queued}>{@render queueLine(q, r.run!)} · {countsOf(r.counts)}</span>
									{:else if bar}
										{#if bar.segments}
											<span class="gaps" style:--s={bar.s} style:--e={bar.e} title={bar.title}></span>
											{#each bar.segments as [a, b] (a)}<span class="span" style:--s={a} style:--e={b} title={bar.title}></span>{/each}
										{:else}
											<span class="span" style:--s={bar.s} style:--e={bar.e}></span>
										{/if}
										<span class="note" class:before={bar.before} style:--s={bar.s} style:--e={bar.e} style:max-width="{bar.room}px" title={bar.title}>{bar.label}</span>
									{:else if r.kind === 'node' && r.worst === 'waiting' && claims.has(r.id)}
										{@const wait = claims.get(r.id)!}
										{@const holder = wait.runId}
										{@const job = holder && (wait.jobKey ?? jobNames.get(holder))}
										<span class="note waiting" title={nodeWaitTechnical([wait])}>claim held by {#if holder}<a href={to(`/runs/${holder}`)}>run {shortRunId(holder)}</a>{#if job}{` (${job})`}{/if}{:else}a run elsewhere{/if}</span>
									{:else if r.kind === 'node' && attention.has(r.node!.nodeKey) && r.worst === 'waiting'}
										<span class="note waiting">ready · waiting to start</span>
									{:else if r.kind === 'node' && note}
										<span class="note waiting">{note(r.node!)}</span>
									{:else if q && !q.upstream}
										<span class="note waiting" title={queueNote(q, r.run!, now)}>{@render queueLine(q, r.run!)} · {countsOf(r.counts)}</span>
									{:else if r.kind !== 'node'}
										<span class="note waiting">{[r.run && attemptFailure(r.run), r.kind === 'job' && blockers.get(r.runId), r.kind === 'job' && r.worst === 'running' && 'starting', countsOf(r.counts)].filter(Boolean).join(' · ')}</span>
									{/if}
								</div>
							{/if}
						</div>
					{/if}
				{/each}
			</div>
		</div>
		{#if mode === 'timeline'}
			<span class="now" style:--t={nowSec} aria-hidden="true"></span>
			{#each shownMarks as m (m.label)}<span class="mark" style:--t={sec(m.at)} aria-hidden="true"></span>{/each}
		{/if}
	</div>
</div>

<style>
	/* A job that read a node built earlier in its run on an older version that changed since. */
	.stale {
		display: inline-flex;
		flex: none;
		color: var(--sb-warning);
	}
	/* A queued job that retries a failed attempt: beside its name, in the tone of what it retries. */
	.retry {
		display: inline-flex;
		flex: none;
		align-items: center;
		gap: 3px;
		padding: 0 5px;
		border: 1px solid color-mix(in srgb, var(--sb-error) 45%, var(--border));
		border-radius: 3px;
		color: var(--sb-error);
		font-size: 11px;
		line-height: 16px;
	}
	/* The retry's last attempt on its row, failed, then its wait in the queue, hatched, until a worker takes it. */
	.span.attempt-failed {
		background: var(--sb-error);
	}
	/* A single job's run's preparation: quiet, so the nodes stay the chart's subject. */
	.line.prep {
		color: var(--sb-text-faint);
		cursor: default;
	}
	.span.prep-bar {
		background: var(--sb-text-faint);
		opacity: 0.55;
	}
	/* A timed step of the preparation: darker than the bar under it, with a hairline between neighbours. */
	.span.prep-step {
		background: var(--sb-text-faint);
		box-shadow: inset -1px 0 0 var(--background);
	}
	.label.excluded {
		opacity: 0.55;
		text-decoration: line-through;
	}
	.span.queued-wait {
		background: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--sb-text-faint) 60%, transparent) 0 2px, transparent 2px 5px);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sb-text-faint) 60%, transparent);
	}
	/* How many of the run's jobs hold a worker, beside the tree's tools. */
	.workers {
		color: var(--muted-foreground);
		font-size: 12px;
		white-space: nowrap;
	}
	/* A job that started on another version than its run: quiet, mono, beside its name. */
	.version {
		flex: none;
		padding: 0 5px;
		border: 1px solid var(--border);
		border-radius: 3px;
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 11px;
		line-height: 16px;
	}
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
		align-items: center;
		gap: 8px;
		padding: 6px 12px;
		border-bottom: 1px solid var(--border-subtle);
	}
	/* The search takes the row; Reset view (and the timeline's zoom) sit at its end, so the bar is one row. */
	.search {
		display: flex;
		min-width: 120px;
		flex: 0 1 300px;
		align-items: center;
		gap: 6px;
		padding: 3px 8px;
		border: 1px solid var(--border);
		border-radius: 2px;
		color: var(--sb-text-faint);
	}
	.search {
		position: relative;
	}
	.suggest {
		position: fixed;
		z-index: 45;
		width: min(300px, calc(100vw - 16px));
		overflow: auto;
		padding: 4px;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--popover);
		color: var(--popover-foreground);
		box-shadow: 0 8px 28px rgb(0 0 0 / 0.22);
		font-size: 12.5px;
	}
	.sg-head {
		padding: 6px 8px 2px;
		color: var(--muted-foreground);
		font-size: 11px;
	}
	.suggest button {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 6px;
		padding: 5px 8px;
		border-radius: 5px;
		text-align: left;
	}
	.suggest button:hover {
		background: var(--accent);
	}
	.suggest button[aria-selected='true'] {
		background: var(--accent);
		font-weight: 600;
	}
	.suggest small {
		margin-left: auto;
		color: var(--muted-foreground);
	}
	.suggest .dot {
		width: 7px;
		height: 7px;
		border-radius: 999px;
		background: var(--muted-foreground);
	}
	.suggest .dot.s-failed {
		background: var(--sb-error);
	}
	.suggest .dot.s-running {
		background: var(--primary);
	}
	.suggest .dot.s-built {
		background: var(--sb-ok, #22c55e);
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
		position: relative;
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
	.line:not(.node) {
		cursor: pointer;
	}
	.line:hover {
		background: color-mix(in srgb, var(--foreground) 4%, transparent);
	}
	/* The name that opens a detail reads as a link on hover, apart from the line that opens or closes. */
	/* Tall enough that the hover underline isn't clipped with the overflow. */
	.label.link {
		cursor: pointer;
		line-height: 20px;
	}
	.label.link:hover {
		text-decoration: underline;
		text-underline-offset: 2px;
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
	/* A long name shrinks in the middle: its start goes behind an ellipsis, its end stays. */
	.label {
		display: inline-flex;
		min-width: 0;
		overflow: hidden;
		text-align: left;
		white-space: nowrap;
	}
	.lhead {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.ltail {
		flex: none;
	}
	.resize {
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc(var(--name) - 3px);
		z-index: 2;
		width: 6px;
		cursor: col-resize;
		touch-action: none;
	}
	.resize:hover,
	.resize:focus-visible {
		background: color-mix(in srgb, var(--primary) 45%, transparent);
		outline: none;
	}
	.node .label {
		font-family: var(--font-mono);
	}
	.job .label {
		font-weight: 500;
	}
	/* The total in a fixed right-hand column, so "N failed" lines up whatever the total's width. */
	.counts {
		display: inline-flex;
		align-items: baseline;
		gap: 8px;
		margin-left: auto;
		flex: none;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.total {
		min-width: 5ch;
		text-align: right;
	}
	.counts b {
		color: var(--sb-error);
		font-weight: 500;
	}
	.blocked {
		color: var(--muted-foreground);
		cursor: help;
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
	/* A job's or folder's first start to its last end, under its busy stretches: there, not work. */
	.gaps {
		position: absolute;
		top: 13px;
		left: calc((var(--s) - var(--v0)) / var(--vspan) * 100%);
		width: calc((var(--e) - var(--s)) / var(--vspan) * 100%);
		border-top: 1px dashed color-mix(in srgb, var(--tone) 55%, transparent);
	}
	.note {
		position: absolute;
		top: 6px;
		left: calc((var(--e) - var(--v0)) / var(--vspan) * 100% + 6px);
		overflow: hidden;
		color: var(--muted-foreground);
		font-size: 11.5px;
		text-overflow: ellipsis;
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
	.note a {
		color: inherit;
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.note a:hover {
		color: var(--foreground);
	}
	/* A version published while the run went: a quiet dashed line, and its name on the axis. Neutral, as it is
	   news, not a state. Jobs to its right started on it or later. */
	.mark {
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc(var(--name) + (var(--t) - var(--v0)) / var(--vspan) * (100% - var(--name)));
		border-left: 1px dashed var(--sb-text-faint);
		pointer-events: none;
	}
	.mark-label {
		position: absolute;
		top: 2px;
		left: calc((var(--t) - var(--v0)) / var(--vspan) * 100%);
		transform: translateX(-50%);
		padding: 0 5px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--background);
		color: var(--foreground);
		font-weight: 500;
		line-height: 16px;
		cursor: default;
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
	.s-not_run {
		--tone: var(--sb-error);
		color: var(--muted-foreground);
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
	/* A node that built with a warning keeps the warning's tone on its bar. */
	.line.node.warn {
		--tone: var(--sb-warning);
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
	/* The row open in the panel beside the page: last, so it shows over a state's tint and edge. */
	.line.focus {
		background: color-mix(in srgb, var(--primary) 18%, var(--background));
		box-shadow: inset 3px 0 0 var(--primary);
	}
	.line.focus .label {
		color: var(--foreground);
		font-weight: 600;
	}
	/* A ticked row: a lighter tint and a thin edge in the accent, under the row open in the panel. */
	.line.ticked:not(.focus) {
		background: color-mix(in srgb, var(--primary) 9%, transparent);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	/* The status mark's square, 24 px to click or tap, laid out as 16 px so the names keep their place. The tick box
	   stays in the page (only unseen) at rest, so screen readers and the keyboard always reach it. */
	.pick {
		position: relative;
		display: inline-grid;
		width: 24px;
		height: 24px;
		flex: none;
		margin: 0 -4px;
		cursor: pointer;
		place-items: center;
	}
	.pick .sb-check {
		position: absolute;
		top: 5px;
		left: 5px;
		margin: 0;
		opacity: 0;
	}
	.line:hover .pick .sb-check,
	.line:focus-within .pick .sb-check,
	.picking .pick .sb-check {
		opacity: 1;
	}
	.line:hover .pick .sb-mark,
	.line:focus-within .pick .sb-mark,
	.picking .pick .sb-mark {
		visibility: hidden;
	}
	.pick .sb-check:focus-visible {
		outline: 2px solid var(--ring, var(--primary));
		outline-offset: 1px;
	}
</style>
