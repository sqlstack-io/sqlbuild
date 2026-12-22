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

<script lang="ts" generics="R extends Run, N extends RunNode">
	// A run's one tree: member jobs, their folders, their nodes. In the Timeline it is the chart's left
	// column, each row with its bar; beside the Graph it is the filter. It opens collapsed and nothing
	// opens by itself: an open folder shows all its nodes, and only the lines in view are drawn. Zoom and
	// pan change two CSS variables, not the rows.
	import { nodeWaitTechnical, waitText, type NodeWait } from '@sqlstack/dagnet-ui/queue';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import { runStatusLabel } from '@sqlstack/dagnet-ui/run-status';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import Button, { buttonVariants } from '@sqlstack/ui-kit/button/button.svelte';
	import * as DropdownMenu from '@sqlstack/ui-kit/dropdown-menu';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import { untrack } from 'svelte';
	import { axisTicks, formatSpan, formatTick, tickStep } from './axis';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import { attemptFailure } from '../run-failure';
	import SuggestMenu, { menuItems, type MenuGroup, type MenuItem } from '../suggest-menu.svelte';
	import { suggestTerms, type RunTerm, type TermKind } from './run-terms';
	import { stateNamed, countsText, HELD_FOLD, NEXT_FOLD, QUEUED_FOLD, queueNote, queueParts, timesOf, UPSTREAM_FOLD, visibleRows, type QueueFold, type RowCounts, type RowState, type TreeRow, type VisibleRow } from './run-tree';
	import type { Run, RunNode } from '../runs';
	import { preparingSpan, type Preparation, type PreparingSpan } from './preparing';
	import { memberVersionTag, type QueuedJob } from './members';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import { clock, groupTiming, timingLines } from './run-timing';
	import { groupedCount, plural } from '@sqlstack/ui-kit/counts';
	import { splitMiddle } from '@sqlstack/ui-kit/list/choice';
	import type { RunTreeViewHost } from './run-tree-view';

	let {
		host,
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
		previous = new Map(),
		picked = false,
		preparing: prep = null,
		prepared = null,
		excluded = new Set(),
		note,
		terms = [],
		tagsOf,
		onselector,
		retriable = new Set(),
		retrying = false,
		onretryjob,
		restartable = new Set(),
		onrestartjob
	}: {
		/** What the app adds: its links, its words for a node, and where the name column's width is kept. */
		host: RunTreeViewHost<N>;
		tree: TreeRow<R, N>[];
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
		ontick?: (row: TreeRow<R, N>, all: boolean) => void;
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
		queued?: ReadonlyMap<string, QueuedJob<R>> | null;
		/** A retried job's attempt before its latest, by the latest's run ID, for its note to name and link to. */
		previous?: ReadonlyMap<string, R | null>;
		/** The tree holds only the jobs a header figure picked: none of them fold away. */
		picked?: boolean;
		/** A single job's run: its worker's preparation before its first node, drawn as the timeline's first line. */
		preparing?: PreparingSpan | null;
		/** A group run's jobs' preparations, by run ID: each open job's first line is its own Preparing line. */
		prepared?: ReadonlyMap<string, Preparation> | null;
		/** Nodes the selection leaves out (`--exclude`): struck through, faintly. */
		excluded?: ReadonlySet<string>;
		/** What a node with no bar says in its place, such as why it was skipped; without it such a node says nothing. */
		note?: (n: N) => string;
		/** The run's jobs, folders, nodes, tags, states and own selectors with their counts, which the Find box suggests. */
		terms?: readonly RunTerm[];
		/** A node's tags: Find also finds a node by one. */
		tagsOf?: (nodeKey: string) => readonly string[];
		/** Adds one of the run's selectors, such as `failed:<id>`, to the selection; without it Find doesn't offer them. */
		onselector?: (text: string) => void;
		/** The jobs whose row offers a retry of their own, by the run ID of their latest attempt. */
		retriable?: ReadonlySet<string>;
		/** A retry or cancel is being sent: the row's retry waits for it. */
		retrying?: boolean;
		onretryjob?: (runId: string) => void;
		/** The running jobs whose row offers to stop and run them again, by the run ID of their latest attempt. */
		restartable?: ReadonlySet<string>;
		onrestartjob?: (runId: string) => void;
	} = $props();

	type Row = TreeRow<R, N>;
	const ROW = 27;
	/** A group run's tree starts at its jobs; a single job's run at its folders. */
	const hasJobs = $derived(tree.some((r) => r.kind === 'job'));
	const OVERSCAN = 8;

	/** The scheduler's write-claim waits by node row ID: the run holding the claim (null for a run elsewhere) and its job. */
	const claims = $derived(new Map<string, NodeWait>(tree.flatMap((job) => (job.run?.waitingFor ?? []).map((w) => [`n:${job.runId}:${w.nodeKey}`, w] as const))));
	/** Each job run's job, to name a claim's holder in this run when the server doesn't. */
	const jobNames = $derived(new Map(tree.map((job) => [job.runId, job.label])));

	// ---- the name column: dragged wider or narrower, remembered per browser ----
	const NAME_KEY = untrack(() => host.nameKey);
	const NAME_DEFAULT = 360;
	let treeBox = $state<DOMRectReadOnly>();
	let nameWant = $state((typeof localStorage !== 'undefined' && Number(localStorage.getItem(NAME_KEY))) || NAME_DEFAULT);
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
	function onrow(e: MouseEvent, act: () => void, row?: Row) {
		if ((e.target as Element).closest('button, input, a, label')) return;
		if (row && ontick && (e.ctrlKey || e.metaKey || e.shiftKey)) return pick(e, row);
		act();
	}

	// ---- picking rows with the keyboard's modifiers: Ctrl/⌘-click adds or takes out a row, Shift-click the rows from the last one picked ----
	let anchor: string | null = null;
	function pick(e: MouseEvent, row: Row) {
		e.preventDefault();
		const at = anchor === null ? -1 : lines.findIndex((l) => l.kind === 'row' && l.row.id === anchor);
		const to = lines.findIndex((l) => l.kind === 'row' && l.row.id === row.id);
		if (!e.shiftKey || at < 0 || to < 0) {
			ontick!(row, tickOf.get(row.id) === 'all');
			anchor = row.id;
			return;
		}
		// The range adds its nodes, and the closed jobs and folders whose nodes it doesn't list; an open one's nodes are in the range already.
		for (const l of lines.slice(Math.min(at, to), Math.max(at, to) + 1)) {
			if (l.kind !== 'row' || (l.open && l.row.kind !== 'node') || tickOf.get(l.row.id) === 'all') continue;
			// A half-ticked one already holds its words, which a tick would take out: its unticked nodes go in instead.
			if (tickOf.get(l.row.id) === 'some') unticked(l.row).forEach((n) => ontick!(n, false));
			else ontick!(l.row, false);
		}
	}
	/** The nodes under `row` not yet ticked. */
	function unticked(row: Row): Row[] {
		if (row.kind === 'node') return tickOf.get(row.id) === 'all' ? [] : [row];
		return row.children.flatMap(unticked);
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
	/** Which jobs have a Preparing line and how many steps it opens to: the lines change with these, not with each event the jobs' preparations are read from. */
	const prepShape = $derived(mode === 'timeline' && prepared ? [...prepared].map(([id, p]) => `${id}:${p.parts.length}${p.under && p.firstStart === null && !p.ended ? '+' : ''}`).join(' ') : '');
	const lines = $derived.by(() => {
		const shaped = prepShape ? untrack(() => prepared) : null;
		return visibleRows(ordered, { open: ui.open, closed: ui.closed, state: stateFilter, search: ui.search.trim().toLowerCase(), tagsOf, selected: ticking ? null : selectedKeys, queued, picked, prepared: shaped });
	});
	// A new state or search opens everything it matches again, rows closed under the last one too.
	// svelte-ignore state_referenced_locally
	let narrowing = `${stateFilter}|${ui.search.trim()}`;
	$effect(() => {
		const now = `${stateFilter}|${ui.search.trim()}`;
		if (now === narrowing) return;
		narrowing = now;
		if (ui.closed.size) untrack(() => (ui.closed = new Set()));
	});

	// ---- Find's suggestions: the run's terms holding what is typed; with nothing typed, its states and own selectors ----
	let finding = $state(false);
	let findAt = $state({ x: 0, y: 0 });
	/** The option the arrows moved to; -1 until they move, so Enter keeps what is typed as the search. */
	let findMoved = $state(-1);
	const findKinds = $derived<TermKind[]>([...(hasJobs ? (['job'] as const) : []), 'folder', 'node', 'tag', 'state', ...(onselector ? (['run'] as const) : [])]);
	const findGroups = $derived(finding ? suggestTerms(terms, ui.search, findKinds, { whenEmpty: ['state', 'run'] }) : []);
	/** What each group shows: a run selector by its run's short ID; picking writes the term itself. */
	const findMenu = $derived<MenuGroup[]>(findGroups.map((g) => ({ name: g.name, items: g.items.map((t) => ({ text: t.kind === 'run' ? t.value.replace(/:.*/, `:${shortRunId(t.value.slice(t.value.indexOf(':') + 1))}`) : t.value, hint: t.hint, count: t.count })) })));
	const findTerms = $derived(findGroups.flatMap((g) => g.items));
	const findActive = $derived(findMoved >= 0 && findMoved < findTerms.length ? findMoved : -1);
	function openFind(e: FocusEvent) {
		const r = (e.currentTarget as HTMLElement).closest('label')!.getBoundingClientRect();
		findAt = { x: r.left, y: r.bottom + 4 };
		findMoved = -1;
		finding = true;
	}
	/** A name or tag becomes the search; a state narrows to it, and one of the run's selectors joins the selection. */
	function pickFind(t: RunTerm) {
		findMoved = -1;
		if (t.kind === 'state') {
			ui.search = '';
			onstate(stateNamed(t.value));
		} else if (t.kind === 'run') {
			ui.search = '';
			onselector?.(t.value);
		} else ui.search = t.value;
		finding = false;
	}
	const pickFindItem = (item: MenuItem) => pickFind(findTerms[menuItems(findMenu).indexOf(item)]);
	function onfindkey(e: KeyboardEvent) {
		// Esc closes the suggestions only, not a drawer open beside the tree.
		if (e.key === 'Escape') {
			if (finding && findTerms.length) e.preventDefault();
			findMoved = -1;
			finding = false;
			return;
		}
		if (!findTerms.length) {
			if (e.key === 'ArrowDown') finding = true;
			return;
		}
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			finding = true;
			const n = findTerms.length;
			findMoved = findActive < 0 && e.key === 'ArrowUp' ? n - 1 : (findActive + (e.key === 'ArrowDown' ? 1 : -1) + n) % n;
		} else if (e.key === 'Tab' && ui.search.trim()) {
			e.preventDefault();
			pickFind(findTerms[Math.max(findActive, 0)]);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			if (findActive >= 0) pickFind(findTerms[findActive]);
			else finding = false;
		}
	}

	// ---- tick boxes: from the selection's keys, counted once per selection ----
	const tickOf = $derived.by(() => {
		const states = new Map<string, 'all' | 'some'>();
		if (!ticking || !selectedKeys) return states;
		const walk = (r: Row): number => {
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
	/** The Preparing line's ID among the lines opened; it opens to a line per step it reported. */
	const PREP = 'preparing';
	const prepOpen = $derived(!!prep?.parts.length && ui.open.has(PREP));
	/** Closed, a Preparing line names the step under way, or the last step done, while it prepares, and how many steps it took once done. */
	const prepLabel = (p: PreparingSpan, open: boolean) =>
		open ? 'Preparing' : p.live ? `Preparing · ${p.under ?? p.parts.at(-1)?.done ?? 'starting'}…` : p.parts.length ? `Preparing · ${plural(p.parts.length, 'step')}` : 'Preparing';
	/**
	 * A group run's job's preparation as it stands now, for its lines in view: only those read the clock. `lines` has a
	 * job's Preparing line only while `prepShape` names it, so `prepared` has it whenever one is drawn.
	 */
	const jobPreparing = (runId: string) => preparingSpan(prepared!.get(runId)!, () => now);
	/** The Preparing line's height above the rows, with its steps' lines when open, in the timeline of a single job's run. */
	const prepTop = $derived(mode === 'timeline' && prep ? ROW * (1 + (prepOpen ? prep.parts.length : 0)) : 0);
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
	let axisBox = $state<DOMRectReadOnly>();
	const trackWidth = $derived(axisBox?.width ?? 800);
	/** The window: the run so far and a margin after it. While the run goes, a building node's bar ends at now, so the
	 * margin holds its words, rows so far and time, up to half the track: a phone's narrow track would cut them short. */
	const fullSpan = $derived.by(() => {
		const words = live ? Math.min(LIVE_WORDS * CHAR_PX + 12, trackWidth / 2) : 0;
		return ends + Math.max(60, ends * 0.2, (ends * words) / (trackWidth - words));
	});
	const span = $derived(ui.vspan || fullSpan);
	const step = $derived(tickStep(span, Math.max(2, Math.floor(trackWidth / 110))));
	/** A label is centred on its tick, so one within half a label of either end would be cut in half there;
	 * only 0 is drawn from its tick rightwards. None are drawn until the axis is measured: ticks placed for the
	 * assumed width would run past a narrower axis, such as a phone's. */
	const ticks = $derived(
		!axisBox ? [] : axisTicks(ui.v0 + span, step).filter((t) => {
			const x = ((t - ui.v0) / span) * trackWidth;
			return t === 0 ? t >= ui.v0 : x >= 20 && x <= trackWidth - 20;
		})
	);
	/** Only the versions published inside the window: one zoomed past would be drawn over the names. */
	const shownMarks = $derived(marks.filter((m) => sec(m.at)! >= ui.v0 && sec(m.at)! <= ui.v0 + span));
	/** Now, only inside the window: past its end the line would widen the rows, which then scroll sideways off their names. */
	const nowShown = $derived(nowSec >= ui.v0 && nowSec <= ui.v0 + span);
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
	/** About how many characters a building node's words take, such as `12,345 rows · 1m 07s so far`. */
	const LIVE_WORDS = 26;
	/** A finished row's words: the clock no longer changes them, so a tick doesn't work them out again. */
	const finishedWords = new WeakMap<Row, { label: string; title: string }>();
	/** A row's bar: a node's from its start to its end; a job's or folder's as its nodes' busy stretches, joined by a faint line across the gaps. */
	function barOf(r: Row): { s: number; e: number; label: string; title: string; before: boolean; room: number; segments: [number, number][] | null } | null {
		const s = sec(r.start);
		if (s === null) return null;
		const e = sec(r.end) ?? nowSec;
		// A job's or folder's number is its elapsed time: from its first node's start to its last node's end, or to now
		// while it is open in a live run, even between nodes. An ended run's nodes that never ran don't keep it counting.
		// Its nodes' work summed is only in its tooltip.
		const timing = r.kind === 'node' ? null : groupTiming(timesOf(r), now, [origin + ui.v0 * 1000, origin + (ui.v0 + span) * 1000], (2 / trackWidth) * span * 1000);
		let words = r.end === null ? undefined : finishedWords.get(r);
		if (!words) {
			// A job still preparing has no node work yet: its time since its worker started.
			const length = formatSpan(Math.max(0, timing && timing.start !== null ? ((r.end === null && live ? now : timing.end!) - timing.start) / 1000 : e - s));
			// A building node's rows so far ride on its bar, ahead of its time: where its words are cut short, as on a
			// phone's narrow track, the count is what stays.
			const rows = r.node?.status === 'running' ? host.soFar(r.node) : null;
			const time = r.end === null ? [rows?.replace(/ so far$/, ''), `${length} so far`].filter(Boolean).join(' · ') : length;
			const action = r.node ? host.did(r.node) : null;
			const lead = (r.kind === 'node' ? [action] : [r.run && attemptFailure(r.run), r.kind === 'job' && blockers.get(r.runId), preparing(r) && 'preparing', r.finishing !== undefined && 'finishing…', countsOf(r.counts)]).filter(Boolean).join(' · ');
			const label = [lead, time].filter(Boolean).join(' · ');
			// A tooltip whose text changes while it shows flashes, so an unfinished row's leaves out the ticking time its words show.
			const title = r.end === null ? [lead, `started ${clock((timing?.start ?? r.start!) - origin)}`].filter(Boolean).join('\n') : timing ? [label, ...timingLines(timing, origin)].join('\n') : label;
			words = { label, title };
			if (r.end !== null) finishedWords.set(r, words);
		}
		// The words go after the bar where they fit, else before it, else on the side with more room, cut short there.
		const after = (1 - (e - ui.v0) / span) * trackWidth - 6;
		const ahead = ((s - ui.v0) / span) * trackWidth - 6;
		// Only a retried job's note starts with its attempt: the clock's redraw of every other row skips the call.
		const need = ((r.kind === 'job' && r.run?.memberAttempt ? attemptWords(r.run) : '') + words.label).length * CHAR_PX;
		const before = after < need && (ahead >= need || ahead > after);
		// A job with no node work yet, such as one still preparing, keeps a plain bar from its worker's start.
		let segments: [number, number][] | null = null;
		if (timing && timing.start !== null) {
			segments = [];
			for (const [a, b] of timing.segments) segments.push([(a - origin) / 1000, (b - origin) / 1000]);
		}
		return { s, e, label: words.label, title: words.title, before, room: Math.max(0, before ? ahead : after), segments };
	}
	/** What a retried job's note starts with, as its `attempt` snippet writes it, for the note's width. */
	const attemptWords = (run: Run) => {
		const before = previous.get(run.id);
		return `attempt ${run.memberAttempt} of ${run.memberAttempt}${before ? ` · previous: ${runStatusLabel[before.status].toLowerCase()}` : ''} · `;
	};
	/** A row's mark: a finishing job's says whether a node inside it failed or didn't run, as its run will end failed. */
	const markOf = (r: Row) => (r.finishing === undefined ? r.worst : r.counts.failed + r.counts.not_run ? 'finishing_failed' : 'finishing');
	/** A running job none of whose nodes has started: its worker is discovering and compiling the project. */
	const preparing = (r: Row) => r.kind === 'job' && r.worst === 'running' && r.counts.running + r.counts.built + r.counts.failed === 0;
	const key = (l: VisibleRow) => (l.kind === 'row' ? l.row.id : l.id);
	/** Each fold's name and, in the timeline, why its jobs wait. */
	const FOLDS: Record<QueueFold, { label: (jobs: number) => string; why: string }> = {
		[QUEUED_FOLD]: { label: (jobs) => `${jobs} jobs queued`, why: 'waiting for a slot or their upstream jobs' },
		[NEXT_FOLD]: { label: (jobs) => `Next to start (${jobs})`, why: 'no upstream job holds these back; a row says what else does' },
		[HELD_FOLD]: { label: (jobs) => `Waiting until a set time (${jobs})`, why: 'held on purpose by not_before; each starts at its time' },
		[UPSTREAM_FOLD]: { label: (jobs) => `Waiting on upstream jobs (${jobs})`, why: 'each starts once the jobs it reads from have finished' }
	};
	/** A retry's last attempt, from its start to its end, then its wait in the queue until now. */
	function retryBar(q: QueuedJob, run: NonNullable<Row['run']>) {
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

<!-- A worker's start, compile, connection and plan before its first node runs: a single job's run's first line, and
     the first line under each open job of a group run. Its steps are in the log too. A click anywhere on the line opens
     or closes its steps; its caret is the keyboard's way. -->
{#snippet prepLine(p: PreparingSpan, open: boolean, toggle: () => void, depth: number, job: string | null)}
	{@const s = sec(p.start)!}
	{@const e = sec(p.end)!}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
	<div class="line prep" class:opens={p.parts.length} data-testid="tree-preparing" role="treeitem" aria-selected="false" aria-level={depth + 1} aria-expanded={p.parts.length ? open : undefined} title={open ? undefined : p.steps.length ? p.steps.join('\n') : 'Starting the worker, compiling and planning'} onclick={(ev) => p.parts.length && onrow(ev, toggle)}>
		<div class="name" style:--depth={depth}>
			{#if p.parts.length}
				<!-- raw-button: opens or closes the preparation's steps -->
				<button class="caret" aria-label="{open ? 'Close' : 'Open'} Preparing{job ? ` of ${job}` : ''}" onclick={toggle}><ChevronRightIcon size={13} class={open ? 'open' : ''} /></button>
			{:else}<span class="caret"></span>{/if}
			<span class="label" data-testid="prep-label">{prepLabel(p, open)}</span>
		</div>
		<div class="track">
			<!-- One plain bar: its steps are named in its words and on their own lines once open. -->
			<span class="span prep-bar" style:--s={s} style:--e={e}></span>
			<span class="note" style:--s={s} style:--e={e}>{formatSpan(e - s)}{p.live ? ' so far' : ''}</span>
		</div>
	</div>
{/snippet}

<!-- A step on the run's axis, from its start to the event that reported it; one without a duration is a tick. Within the
     Preparing bar: a step stamped after the first node started by a clock ahead ends with it. -->
{#snippet stepLine(p: PreparingSpan, step: PreparingSpan['parts'][number], depth: number)}
	{@const a = sec(Math.min(step.start, p.end))!}
	{@const b = sec(Math.min(step.end, p.end))!}
	<div class="line prep step" data-testid="prep-row" role="treeitem" aria-selected="false" aria-level={depth + 1} title={step.label}>
		<div class="name" style:--depth={depth}><span class="caret"></span><span class="label">{step.name}</span></div>
		<div class="track">
			<span class="span prep-step" style:--s={a} style:--e={b}></span>
			{#if b > a}<span class="note" style:--s={a} style:--e={b}>{formatSpan(b - a)}</span>{/if}
		</div>
	</div>
{/snippet}

<!-- A ready job's place and what holds it back, each run it names a link. -->
<!-- A retried job's attempt, ahead of what its note says: the attempt before it links to its own run. -->
{#snippet attempt(run: Run | null | undefined)}
	{@const before = run && previous.get(run.id)}
	{#if run?.memberAttempt}<span data-testid="job-attempt">attempt {run.memberAttempt} of {run.memberAttempt}{#if before}{' · '}<a href={host.to(`/runs/${before.id}`)} title="Open attempt {before.memberAttempt ?? 1}, run {shortRunId(before.id)}">previous: {runStatusLabel[before.status].toLowerCase()}</a>{/if}{' · '}</span>{/if}
{/snippet}

{#snippet queueLine(q: QueuedJob, run: Run)}{#each queueParts(q, run, now) as part, i (i)}{#if part.href}<a href={host.to(part.href)}>{part.text}</a>{:else}{part.text}{/if}{/each}{/snippet}

<div class="run-tree" class:filter={mode === 'filter'} data-testid="run-tree" style:--v0={ui.v0} style:--vspan={span} style:--name={mode === 'timeline' ? `${nameW}px` : undefined} bind:contentRect={treeBox}>
	<div class="bar">
		<label class="search">
			<SearchIcon size={13} aria-hidden="true" />
			<input
				placeholder={hasJobs ? 'Find a job, folder or node' : 'Find a folder or node'}
				bind:value={ui.search}
				aria-label={hasJobs ? 'Find a job, folder or node' : 'Find a folder or node'}
				autocomplete="off"
				spellcheck="false"
				onfocus={openFind}
				oninput={() => ((finding = true), (findMoved = -1))}
				onblur={() => setTimeout(() => (finding = false), 120)}
				onkeydown={onfindkey}
			/>
		</label>
		{#if finding && findTerms.length}
			<!-- Fixed, so the tree's own scrolling box never clips it. -->
			<SuggestMenu groups={findMenu} active={findActive} onpick={pickFindItem} label="Find suggestions" testid="find-suggestions" style="position: fixed; left: {findAt.x}px; top: {findAt.y}px; min-width: 260px; max-height: min(320px, calc(100vh - {findAt.y}px - 12px))" />
		{/if}
		{#if stateFilter}
			<span class="chip" data-testid="tree-state-filter">Only {stateFilter}
				<!-- raw-button: clears the header figure's filter -->
				<button aria-label="Show every state" onclick={() => onstate(null)}><XIcon size={12} /></button>
			</span>
		{/if}
		<span class="grow"></span>
		{#if mode === 'timeline'}
			<Button variant="outline" size="icon-sm" aria-label="Zoom out" onclick={() => zoom(1 / 1.5)}><MinusIcon size={14} /></Button>
			<Button variant="outline" size="icon-sm" aria-label="Zoom in" onclick={() => zoom(1.5)}><PlusIcon size={14} /></Button>
		{/if}
		<!-- The graph's fit control draws the same ↺. -->
		<Button variant="outline" size="icon-sm" aria-label="Reset view" title="Reset view" onclick={resetView} data-testid="reset-view"><RotateCcwIcon size={14} /></Button>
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
				{@render prepLine(prep, prepOpen, () => toggleOpen(PREP, prepOpen), 0, null)}
				{#if prepOpen}{#each prep.parts as step, i (i)}{@render stepLine(prep, step, 1)}{/each}{/if}
			{/if}
			<div style:transform="translateY({first * ROW}px)">
				{#each inView as line (key(line))}
					{#if line.kind === 'prep'}
						{@render prepLine(jobPreparing(line.runId), line.open, () => toggleOpen(line.id, line.open), line.depth, jobNames.get(line.runId) ?? null)}
					{:else if line.kind === 'step'}
						{@const p = jobPreparing(line.runId)}
						{@render stepLine(p, p.parts[line.index], line.depth)}
					{:else if line.kind === 'fold'}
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
						<div class="line {r.kind} s-{r.worst}" class:warn={r.node?.status === 'warn'} class:focus={focus === r.id} class:ticked={tickOf.get(r.id) === 'all'} role="treeitem" aria-selected={focus === r.id} aria-level={line.depth + 1} aria-expanded={r.kind === 'node' ? undefined : line.open} data-row={r.id} onmousedown={(e) => e.shiftKey && ontick && e.preventDefault()} onclick={(e) => onrow(e, () => (r.kind === 'node' ? onopennode(r.node!.nodeKey) : toggleOpen(r.id, line.open)), r)}>
							<div class="name" style:--depth={line.depth}>
								{#if r.kind !== 'node'}
									<!-- raw-button: opens or closes a branch of the tree -->
									<button class="caret" aria-label={line.open ? `Close ${r.label}` : `Open ${r.label}`} onclick={() => toggleOpen(r.id, line.open)}><ChevronRightIcon size={13} class={line.open ? 'open' : ''} /></button>
								{:else}<span class="caret"></span>{/if}
								{#if ticking}{@const tick = tickOf.get(r.id)}
									<!-- The status mark, and in its place the tick box on hover, focus, or once anything is ticked; the
									     whole 24 px square ticks, so a tap on the mark works without hover. -->
									<label class="pick" title={mode === 'filter' ? 'Add to the selection, which narrows the view beside the tree, or take it out (Ctrl/⌘-click a row; Shift-click for a range)' : 'Add to the selection, or take it out (Ctrl/⌘-click a row; Shift-click for a range)'}
										><input type="checkbox" class="sb-check" checked={tick === 'all'} indeterminate={tick === 'some'} aria-label="Select {r.label}" onchange={() => ((anchor = r.id), ontick!(r, tick === 'all'))} /><span class="sb-mark" data-state={markOf(r)}></span></label>
								{:else}<span class="sb-mark" data-state={markOf(r)}></span>{/if}
								{#if r.kind === 'folder'}
									<span class="label" title={r.label}><span class="lhead">{parts.head}</span>{#if parts.tail}<span class="ltail">{parts.tail}</span>{/if}</span>
								{:else}
									<!-- raw-button: a node's or a job's detail, in the panel beside the page; a job also opens -->
									<button class="label link" title={r.kind === 'job' ? `${r.label}: show its detail` : r.label} onclick={(e) => {
											if (ontick && (e.ctrlKey || e.metaKey || e.shiftKey)) return pick(e, r);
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
								{#if r.kind === 'job' && (retriable.has(r.runId) || restartable.has(r.runId))}
									<!-- A job that built nothing retries on its own here, and a running one stops and runs again; the Rerun menu retries every failed job at once. -->
									<DropdownMenu.Root>
										<DropdownMenu.Trigger class={buttonVariants({ variant: 'ghost', size: 'icon-xs' })} aria-label="Actions for {r.label}" data-testid="job-menu"><EllipsisIcon /></DropdownMenu.Trigger>
										<DropdownMenu.Content align="end" class={retriable.has(r.runId) ? 'w-36' : 'w-60'}>
											{#if retriable.has(r.runId)}
												<DropdownMenu.Item disabled={retrying} onSelect={() => onretryjob?.(r.runId)}>Retry job</DropdownMenu.Item>
											{:else}
												<DropdownMenu.Item disabled={retrying} onSelect={() => onrestartjob?.(r.runId)}>Rerun (stops this job first)</DropdownMenu.Item>
											{/if}
										</DropdownMenu.Content>
									</DropdownMenu.Root>
								{/if}
							</div>
							{#if mode === 'timeline'}
								<div class="track">
									{#if q?.retry}
										{@const rb = retryBar(q, r.run!)}
										{#if rb.from !== null}<span class="span attempt-failed" style:--s={rb.from} style:--e={rb.to} title={rb.failed}></span>{/if}
										<span class="span queued-wait" style:--s={rb.queuedAt} style:--e={nowSec} title={rb.queued}></span>
										<span class="note" style:--s={rb.queuedAt} style:--e={nowSec} style:max-width="{rb.room}px" title={rb.queued}>{@render attempt(r.run)}{@render queueLine(q, r.run!)} · {countsOf(r.counts)}</span>
									{:else if bar}
										{#if bar.segments}
											<span class="gaps" style:--s={bar.s} style:--e={bar.e} title={bar.title}></span>
											{#each bar.segments as [a, b] (a)}<span class="span" style:--s={a} style:--e={b} title={bar.title}></span>{/each}
										{:else}
											<span class="span" style:--s={bar.s} style:--e={bar.e}></span>
										{/if}
										<!-- After its last node, until its run ends: the worker finishing the run. -->
										{#if r.finishing !== undefined}<span class="span finish-bar" style:--s={sec(r.finishing)} style:--e={nowSec} title="Every node has ended; the worker is finishing the run"></span>{/if}
										<span class="note" class:before={bar.before} style:--s={bar.s} style:--e={bar.e} style:max-width="{bar.room}px" title={bar.title}>{@render attempt(r.kind === 'job' ? r.run : null)}{bar.label}</span>
									{:else if r.kind === 'node' && r.worst === 'waiting' && claims.has(r.id)}
										{@const wait = claims.get(r.id)!}
										{@const holder = wait.runId}
										{@const job = holder && (wait.jobKey ?? jobNames.get(holder))}
										<span class="note waiting" title={nodeWaitTechnical([wait])}>claim held by {#if holder}<a href={host.to(`/runs/${holder}`)}>run {shortRunId(holder)}</a>{#if job}{` (${job})`}{/if}{:else}a run elsewhere{/if}</span>
									{:else if r.kind === 'node' && attention.has(r.node!.nodeKey) && r.worst === 'waiting'}
										<span class="note waiting">ready · waiting to start</span>
									{:else if r.kind === 'node' && note}
										<span class="note waiting">{note(r.node!)}</span>
									{:else if q && !q.upstream}
										<span class="note waiting" title={queueNote(q, r.run!, now)}>{@render attempt(r.kind === 'job' ? r.run : null)}{@render queueLine(q, r.run!)} · {countsOf(r.counts)}</span>
									{:else if r.kind !== 'node'}
										<span class="note waiting">{@render attempt(r.kind === 'job' ? r.run : null)}{[r.run && attemptFailure(r.run), r.kind === 'job' && blockers.get(r.runId), r.kind === 'job' && r.worst === 'running' && 'starting', countsOf(r.counts)].filter(Boolean).join(' · ')}</span>
									{/if}
								</div>
							{/if}
						</div>
					{/if}
				{/each}
			</div>
			<!-- Inside the rows' full height, not the scroller's view, so the lines reach every row, scrolled or not. -->
			{#if mode === 'timeline'}
				{#if nowShown}<span class="now" style:--t={nowSec} aria-hidden="true"></span>{/if}
				{#each shownMarks as m (m.label)}<span class="mark" style:--t={sec(m.at)} aria-hidden="true"></span>{/each}
			{/if}
		</div>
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
		border-radius: var(--radius);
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
	.line.prep.opens {
		cursor: pointer;
	}
	.span.prep-bar {
		background: var(--sb-text-faint);
		opacity: 0.55;
	}
	/* A step's bar on its own line: darker than the Preparing bar. */
	.span.prep-step {
		background: var(--sb-text-faint);
	}
	.label.excluded {
		opacity: 0.55;
		text-decoration: line-through;
	}
	/* A job's time between its last node and its run's end, hatched in the running colour. */
	.span.finish-bar {
		background: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--sb-running) 60%, transparent) 0 2px, transparent 2px 5px);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sb-running) 60%, transparent);
	}
	.span.queued-wait {
		background: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--sb-text-faint) 60%, transparent) 0 2px, transparent 2px 5px);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sb-text-faint) 60%, transparent);
	}
	/* A job that started on another version than its run: quiet, mono, beside its name. */
	.version {
		flex: none;
		padding: 0 5px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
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
	/* The search takes the row and is what shrinks; Reset view (and the timeline's zoom) sit whole at its end, so the
	   bar is one row however narrow the column. */
	.search {
		display: flex;
		min-width: 0;
		flex: 0 1 300px;
		align-items: center;
		gap: 6px;
		padding: 3px 8px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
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
	.space {
		position: relative;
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
		/* Its right edge is now, so at the window's end it stays inside the rows. */
		margin-left: -1px;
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
