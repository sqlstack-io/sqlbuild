<script lang="ts">
	// MOCK-UP (mock/group-run-ui): a group run's timeline, selective by default. One row per member job, its
	// bar from start to end and its counts. Opening a member shows what needs a look: failed, running and
	// ready-but-held nodes; its built nodes fold into one row that opens on click. "Show every node" draws
	// every node, but only those inside the visible time window. Members with a failure open by themselves,
	// failed node in view. Reset view returns to all of that, zoom and pan included.
	// Zoom and pan change two custom properties (--v0, --vspan); bars are placed in CSS from them.
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Button from '$lib/components/ui/button/button.svelte';
	import { nodeLabel, nodeStatusTone } from '$lib/operate/labels';
	import { runStatusTone } from '$lib/status';
	import type { RunEdge, RunNode } from '$lib/api';
	import { onMount, tick } from 'svelte';
	import { attentionNodes, countsText, spanText, type MemberSummary } from './utils/group-members';

	let {
		members,
		edges,
		origin,
		now,
		single = false,
		selected = [],
		onopen
	}: {
		members: MemberSummary[];
		edges: RunEdge[];
		/** Time zero (ms): the run's start. */
		origin: number;
		now: number;
		/** One member: its nodes shown directly, without its own row to open. */
		single?: boolean;
		selected?: string[];
		onopen: (nodeKey: string) => void;
	} = $props();

	const sec = (iso: string | null) => (iso ? (Date.parse(iso) - origin) / 1000 : null);
	const endSec = (m: MemberSummary) => ((m.end ?? (m.start != null ? now : origin)) - origin) / 1000;
	const total = $derived(Math.max(60, ...members.map((m) => (m.start != null ? endSec(m) : 0))));

	// ---- the view: a time window, in seconds from the start ----
	let v0 = $state(0);
	let vspan = $state(0);
	// Room after the last bar for its label: a live run's bars all end at now.
	const fullSpan = $derived(total + Math.max(60, total * 0.22));
	const span = $derived(vspan || fullSpan);
	const zoomed = $derived(vspan !== 0 || v0 !== 0);
	function zoomAt(factor: number, at = v0 + span / 2) {
		const next = Math.min(fullSpan * 1.5, Math.max(20, span / factor));
		v0 = Math.max(0, at - ((at - v0) / span) * next);
		vspan = next;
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
		if (!trackEl) return;
		if (e.ctrlKey || e.metaKey) {
			e.preventDefault();
			const r = trackEl.getBoundingClientRect();
			zoomAt(Math.exp(-e.deltaY / 300), v0 + ((e.clientX - r.left) / r.width) * span);
		} else if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
			e.preventDefault();
			v0 = Math.max(0, v0 + (e.deltaX / trackW) * span);
			vspan = span;
		}
	}
	let drag: { x: number; v0: number } | null = null;
	function onpointerdown(e: PointerEvent) {
		if ((e.target as HTMLElement).closest('button, a')) return;
		drag = { x: e.clientX, v0 };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onpointermove(e: PointerEvent) {
		if (!drag) return;
		v0 = Math.max(0, drag.v0 - ((e.clientX - drag.x) / trackW) * span);
		vspan = span;
	}

	// Axis ticks across the window, about every 110px.
	const STEPS = [5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];
	const step = $derived(STEPS.find((s) => (s / span) * trackW >= 110) ?? 7200);
	const ticks = $derived(Array.from({ length: Math.ceil(span / step) + 1 }, (_, i) => Math.ceil(v0 / step) * step + i * step).filter((t) => t <= v0 + span));
	const tickText = (t: number) => (t < 3600 ? `${Math.floor(t / 60)}:${String(Math.round(t % 60)).padStart(2, '0')}` : `${Math.floor(t / 3600)}h${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}`);

	// ---- what is open ----
	let open = $state<Set<string>>(new Set());
	let builtOpen = $state<Set<string>>(new Set());
	let showAll = $state(false);
	let failedOpen = $state<Set<string>>(new Set());
	const FAILED_SHOWN = 5;
	/** Members opened because they failed; closing one keeps it closed until Reset view. */
	const autoOpened = new Set<string>();
	$effect(() => {
		const failing = members.filter((m) => m.counts.failed && !autoOpened.has(m.run.id));
		if (!failing.length) return;
		for (const m of failing) autoOpened.add(m.run.id);
		open = new Set([...open, ...failing.map((m) => m.run.id)]);
		void tick().then(() => scroller?.querySelector('[data-failed]')?.scrollIntoView({ block: 'nearest' }));
	});
	const isOpen = (id: string) => single || open.has(id);
	function toggle(set: Set<string>, id: string): Set<string> {
		const next = new Set(set);
		if (!next.delete(id)) next.add(id);
		return next;
	}
	function resetView() {
		v0 = 0;
		vspan = 0;
		showAll = false;
		builtOpen = new Set();
		failedOpen = new Set();
		autoOpened.clear();
		open = new Set(members.filter((m) => m.counts.failed).map((m) => m.run.id));
		for (const id of open) autoOpened.add(id);
		if (scroller) scroller.scrollTop = 0;
		void tick().then(() => scroller?.querySelector('[data-failed]')?.scrollIntoView({ block: 'nearest' }));
	}

	type Row =
		| { kind: 'member'; m: MemberSummary }
		| { kind: 'node'; m: MemberSummary; n: RunNode; why?: 'ready' }
		| { kind: 'more'; m: MemberSummary; text: string }
		| { kind: 'built'; m: MemberSummary; count: number; open: boolean }
		| { kind: 'failed-more'; m: MemberSummary; count: number; open: boolean }
		| { kind: 'note'; m: MemberSummary; text: string };
	const inWindow = (n: RunNode) => {
		const s = sec(n.startedAt);
		if (s == null) return false;
		const e = sec(n.endedAt) ?? (now - origin) / 1000;
		return e >= v0 && s <= v0 + span;
	};
	const byStart = (a: RunNode, b: RunNode) => (a.startedAt ?? '￿').localeCompare(b.startedAt ?? '￿');
	const READY_SHOWN = 8;
	const rows = $derived.by((): Row[] => {
		const out: Row[] = [];
		for (const m of members) {
			if (!single) out.push({ kind: 'member', m });
			if (!isOpen(m.run.id)) continue;
			if (showAll) {
				const shown = m.nodes.filter(inWindow).sort(byStart);
				for (const n of shown) out.push({ kind: 'node', m, n });
				const hidden = m.nodes.length - shown.length;
				if (hidden) out.push({ kind: 'note', m, text: `${hidden.toLocaleString('en')} more outside this window or not started` });
				continue;
			}
			const a = attentionNodes(m, edges);
			const allFailed = failedOpen.has(m.run.id);
			for (const n of allFailed ? a.failed : a.failed.slice(0, FAILED_SHOWN)) out.push({ kind: 'node', m, n });
			if (a.failed.length > FAILED_SHOWN) out.push({ kind: 'failed-more', m, count: a.failed.length - FAILED_SHOWN, open: allFailed });
			for (const n of a.running.sort(byStart)) out.push({ kind: 'node', m, n });
			for (const n of a.ready.slice(0, READY_SHOWN)) out.push({ kind: 'node', m, n, why: 'ready' });
			if (a.ready.length > READY_SHOWN) out.push({ kind: 'more', m, text: `${a.ready.length - READY_SHOWN} more ready, waiting for a free slot` });
			if (a.built.length) {
				const bo = builtOpen.has(m.run.id);
				out.push({ kind: 'built', m, count: a.built.length, open: bo });
				if (bo) {
					const shown = a.built.filter(inWindow).sort(byStart);
					for (const n of shown) out.push({ kind: 'node', m, n });
					if (shown.length < a.built.length) out.push({ kind: 'note', m, text: `${(a.built.length - shown.length).toLocaleString('en')} more built outside this window` });
				}
			}
			const waiting = a.other.filter((n) => n.status === 'pending').length;
			const skipped = a.other.length - waiting;
			if (waiting || skipped) out.push({ kind: 'note', m, text: [skipped && `${skipped} skipped`, waiting && `${waiting.toLocaleString('en')} waiting for what they read`].filter(Boolean).join(' · ') });
		}
		return out;
	});
	const drawnNodes = $derived(rows.filter((r) => r.kind === 'node').length);
	const allNodes = $derived(members.reduce((a, m) => a + m.nodes.length, 0));
	const nodeDur = (n: RunNode) => {
		const s = sec(n.startedAt);
		if (s == null) return '';
		const e = sec(n.endedAt);
		return e == null ? `${spanText((now - origin) / 1 - s * 1000)} so far` : spanText((e - s) * 1000);
	};
	/** A failure's reason, short: what is missing, or the error's first clause. */
	const shortError = (text: string | null) => (text?.match(/needs (\w+)/)?.[1] ? `${text.match(/needs (\w+)/)![1]} isn't set` : (text?.split(/[:.](\s|$)/)[0] ?? ''));
	const memberTone = (m: MemberSummary) => (m.counts.failed && m.run.status === 'running' ? 'var(--sb-error)' : runStatusTone[m.run.status]);
</script>

<div class="gt" data-testid="group-timeline">
	<div class="head">
		<label class="toggle" title="Draw every node of the open jobs, only those inside the time window on screen">
			<input type="checkbox" class="sb-check" bind:checked={showAll} data-testid="show-every-node" /> Show every node
		</label>
		<span class="faint count" data-testid="drawn-count">{drawnNodes.toLocaleString('en')} of {allNodes.toLocaleString('en')} nodes drawn</span>
		<span class="spacer"></span>
		<div class="zoom">
			<Button variant="ghost" size="icon-sm" onclick={() => zoomAt(1 / 1.5)} title="Zoom out" aria-label="Zoom out"><MinusIcon /></Button>
			<Button variant="ghost" size="icon-sm" onclick={() => zoomAt(1.5)} title="Zoom in" aria-label="Zoom in"><PlusIcon /></Button>
		</div>
		<Button size="sm" onclick={resetView} title="Back to the whole run: every job closed except those that failed" data-testid="reset-view">Reset view</Button>
	</div>
	<div class="axis">
		<span class="gutter">{single ? 'Node' : 'Job'}</span>
		<div class="track axis-track" style:--v0={v0} style:--vspan={span}>
			{#each ticks as t (t)}<span class="tick" style:--s={t}>{tickText(t)}</span>{/each}
		</div>
	</div>
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div class="body sb-scroll" bind:this={scroller} {onwheel} {onpointerdown} {onpointermove} onpointerup={() => (drag = null)} style:--v0={v0} style:--vspan={span}>
		<div class="grid-lines" aria-hidden="true">
			<span class="gutter"></span>
			<div class="track" bind:this={trackEl}>{#each ticks as t (t)}<span class="line" style:--s={t}></span>{/each}{#if now - origin > 0}<span class="now" style:--s={(now - origin) / 1000} title="Now"></span>{/if}</div>
		</div>
		{#each rows as row, i (row.kind === 'member' ? `m-${row.m.run.id}` : row.kind === 'node' ? `n-${row.m.run.id}-${row.n.nodeKey}` : `${row.kind}-${row.m.run.id}-${i}`)}
			{#if row.kind === 'member'}
				{@const m = row.m}
				{@const o = isOpen(m.run.id)}
				<div class="row member" class:open={o} data-testid="job-row">
					<button class="gutter name" onclick={() => (open = toggle(open, m.run.id))} aria-expanded={o} title="{o ? 'Fold' : 'Open'} {m.key}">
						<span class="chev" class:o><ChevronRightIcon size={13} /></span>
						<i class="dot" style:background={memberTone(m)}></i>
						<span class="mono">{m.key}</span>
						<span class="n">{m.counts.total.toLocaleString('en')}</span>
					</button>
					<div class="track">
						{#if m.start != null}
							<span class="bar" class:live={m.run.status === 'running'} style:--s={(m.start - origin) / 1000} style:--e={endSec(m)} style:background={memberTone(m)}></span>
							<span class="label" style:--e={endSec(m)}><b class:bad={m.counts.failed}>{countsText(m.counts, m.run.status === 'running')}</b> · {spanText((m.end ?? now) - m.start)}{m.run.status === 'running' ? ' so far' : ''}</span>
						{:else}
							<span class="label waiting" style:--e={(now - origin) / 1000}>queued{m.waitingFor.length ? ` · waits for ${m.waitingFor.join(', ')}` : ''}</span>
						{/if}
					</div>
				</div>
			{:else if row.kind === 'node'}
				{@const n = row.n}
				{@const s = sec(n.startedAt)}
				<!-- A node of an open job: a click opens it in the drawer. -->
				<div class="row node" class:sel={selected.includes(n.nodeKey)} data-failed={n.status === 'failed' ? '' : undefined} role="button" tabindex="0" onclick={() => onopen(n.nodeKey)} onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && onopen(n.nodeKey)} title={n.nodeKey}>
					<span class="gutter name" class:bad={n.status === 'failed'}><span class="mono">{nodeLabel(n.nodeKey)}</span></span>
					<div class="track">
						{#if s != null}
							<span class="bar thin" class:live={n.status === 'running'} style:--s={s} style:--e={sec(n.endedAt) ?? (now - origin) / 1000} style:background={nodeStatusTone[n.status]}></span>
							<span class="label" style:--e={sec(n.endedAt) ?? (now - origin) / 1000}>{n.status === 'failed' ? `failed · ${shortError(n.errorMessage)}` : nodeDur(n)}</span>
						{:else}
							<span class="label waiting" style:--e={(now - origin) / 1000}>{row.why === 'ready' ? 'ready · waiting for a free slot' : n.status}</span>
						{/if}
					</div>
				</div>
			{:else if row.kind === 'failed-more'}
				<div class="row sub">
					<button class="gutter name built bad" onclick={() => (failedOpen = toggle(failedOpen, row.m.run.id))} aria-expanded={row.open}>
						{row.open ? 'Fewer failures' : `${row.count} more failed`} <span class="chev" class:o={row.open}><ChevronRightIcon size={12} /></span>
					</button>
					<div class="track"></div>
				</div>
			{:else if row.kind === 'built'}
				<div class="row sub">
					<button class="gutter name built" onclick={() => (builtOpen = toggle(builtOpen, row.m.run.id))} aria-expanded={row.open} data-testid="built-summary">
						<i class="dot" style:background="var(--sb-success)"></i>{row.count.toLocaleString('en')} built <span class="chev" class:o={row.open}><ChevronRightIcon size={12} /></span>
					</button>
					<div class="track"></div>
				</div>
			{:else}
				<div class="row sub"><span class="gutter name faint note">{row.text}</span><div class="track"></div></div>
			{/if}
		{/each}
	</div>
</div>

<style>
	.gt {
		--gutter: 300px;
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		font-size: 12.5px;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 4px 12px;
		border-bottom: 1px solid var(--border-subtle);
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
		cursor: grab;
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
		height: 28px;
		align-items: center;
		border-bottom: 1px solid color-mix(in srgb, var(--border-subtle) 60%, transparent);
	}
	.row .track {
		height: 100%;
	}
	.row.member {
		--label-w: 330px;
		height: 34px;
		background: var(--card);
	}
	.row.member.open {
		background: var(--sb-surface-low);
	}
	.row.node {
		cursor: pointer;
	}
	.row.node:hover,
	.row.sel {
		background: var(--accent);
	}
	.gutter {
		overflow: hidden;
		padding: 0 12px;
		white-space: nowrap;
	}
	.name {
		display: flex;
		height: 100%;
		align-items: center;
		gap: 7px;
		text-align: left;
	}
	.row.node .name,
	.row.sub .name {
		padding-left: 46px;
	}
	.name .mono {
		overflow: hidden;
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
		text-overflow: ellipsis;
	}
	.member .name .mono {
		font-weight: 500;
	}
	.name .n {
		margin-left: auto;
		color: var(--sb-text-faint);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
	}
	.name.bad,
	.bad {
		color: var(--sb-error);
	}
	.built {
		color: var(--muted-foreground);
	}
	.built:hover {
		color: var(--foreground);
	}
	.note {
		font-size: 11.5px;
	}
	.chev {
		display: inline-flex;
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
		opacity: 0.85;
		transform: translateY(-50%);
	}
	.bar.thin {
		height: 8px;
	}
	.bar.live {
		opacity: 1;
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--sb-running) 40%, transparent);
	}
	.label {
		position: absolute;
		top: 50%;
		/* After its bar, or kept inside the track's right edge, over the bar's end, when the bar runs to it. */
		left: min(calc((var(--e) - var(--v0)) / var(--vspan) * 100% + 8px), calc(100% - var(--label-w, 250px)));
		padding: 0 4px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--card) 88%, transparent);
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
		transform: translateY(-50%);
	}
	.label b {
		color: var(--foreground);
		font-weight: 500;
	}
	.label b.bad {
		color: var(--sb-error);
	}
	.label.waiting {
		left: 8px;
		color: var(--sb-text-faint);
	}
	.faint {
		color: var(--sb-text-faint);
	}
</style>
