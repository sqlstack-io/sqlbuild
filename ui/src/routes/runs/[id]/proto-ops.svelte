<script lang="ts">
	// Prototype only, never on main: the run page's right-click menu, multi-select with Ctrl/⌘ and Shift, the
	// selection bar, and rerun, cancel and restart behind a confirmation.
	// Rerun on a group run still going retries the chosen jobs in place; on an ended run it starts a new run, linked
	// as its rerun, and opens it. Cancel and restart say what they would send.
	import { goto } from '$app/navigation';
	import Button from '$lib/components/ui/button/button.svelte';
	import type { Run, RunEdge, RunNode } from '$lib/api';
	import { groupedCount, plural } from '$lib/format/plural';
	import { shortRunId } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { isActiveRun } from '$lib/status';
	import { keysUnder, type TreeRow } from './utils/run-tree';
	import { rerunChoices, type RerunChoice } from './utils/rerun-choices';

	const RESTART_TIP = 'Stops this job and starts it again on the latest code';

	let {
		run,
		group,
		tree,
		nodes,
		edges,
		selected,
		plan,
		onselect,
		onclear,
		onlog,
		onrefresh,
		children
	}: {
		/** The run the page shows. */
		run: Run | null;
		/** Whether it is a group run. */
		group: boolean;
		tree: readonly TreeRow[];
		nodes: readonly RunNode[];
		edges: readonly RunEdge[];
		/** The node keys the selection holds. */
		selected: readonly string[];
		/** The Plan page's link for the selection, if any. */
		plan: string | null;
		/** Adds the keys to the selection, or takes them out. */
		onselect: (keys: string[], on: boolean) => void;
		onclear: () => void;
		/** Narrows the log to these nodes. */
		onlog: (keys: string[]) => void;
		/** Reads the run again, after a retry inside it. */
		onrefresh: () => void;
		children: import('svelte').Snippet;
	} = $props();

	/** What a right-click landed on: some nodes, named, and the job row when it was one. */
	type Target = { label: string; keys: string[]; job: TreeRow | null };
	type Confirm = { title: string; body: string[]; action: string; danger?: boolean; go: () => Promise<void> | void };
	type ProtoClient = {
		protoRerun(scope: unknown, sourceRunId: string, nodes: string[]): Promise<string>;
		protoRetryInRun(scope: unknown, groupRunId: string, jobKey: string, nodes: string[]): Promise<string>;
	};

	const rows = $derived.by(() => {
		const out = new Map<string, TreeRow>();
		const walk = (r: TreeRow) => {
			out.set(r.id, r);
			for (const c of r.children) walk(c);
		};
		tree.forEach(walk);
		return out;
	});
	const jobRows = $derived(tree.filter((r) => r.kind === 'job' && r.run?.jobKey));
	const jobByKey = $derived(new Map(jobRows.map((r) => [r.run!.jobKey!, r])));
	const jobByRun = $derived(new Map(jobRows.map((r) => [r.runId, r])));
	const nodeBy = $derived(new Map(nodes.map((n) => [n.nodeKey, n])));
	const label = (key: string) => key.replace(/^[a-z_]+:/, '');
	const live = $derived(!!run && isActiveRun(run.status));
	const running = (r: TreeRow | null) => !!r?.run && ['launched', 'running', 'unresponsive'].includes(r.run.status);
	const waiting = (r: TreeRow) => r.run?.status === 'queued';
	const ended = (r: TreeRow) => !!r.run && !isActiveRun(r.run.status);
	/** Rerun applies to an ended run, and inside a group run still going; a single job still running only cancels or restarts. */
	const canRerun = $derived(!!run && (!live || group));
	/** Inside a running group, only nodes of a job that has ended can be retried; a running job restarts instead. */
	const rerunnable = (keys: readonly string[]) => canRerun && (!live || keys.some((k) => { const j = jobByRun.get(nodeBy.get(k)?.runId ?? ''); return !!j && ended(j); }));

	let menu = $state<{ x: number; y: number; target: Target; choices: RerunChoice[] } | null>(null);
	let barMenu = $state(false);
	let confirm = $state<Confirm | null>(null);
	let notice = $state<string | null>(null);
	let busy = $state(false);

	// ---- picking: a right-click's target, and Ctrl/⌘ and Shift clicks ----

	/** The node key a graph card names: a group graph's job cards are `member:<job>`, node cards maybe after a kind. */
	function cardKey(el: Element): string | null {
		const raw = el.closest('.svelte-flow__node')?.getAttribute('data-id') ?? null;
		if (!raw) return null;
		if (raw.startsWith('member:')) return raw;
		return nodeBy.has(raw) ? raw : raw.replace(/^[a-z]+:(?=[a-z_]+:)/, '');
	}

	/** The target an element names: a tree row, a timeline row or a graph card. */
	function rawTarget(el: Element): Target | null {
		const row = el.closest('[data-row]')?.getAttribute('data-row');
		if (row && rows.has(row)) {
			const r = rows.get(row)!;
			return { label: r.label, keys: keysUnder(r), job: r.kind === 'job' ? r : null };
		}
		const bar = el.closest('[data-node]')?.getAttribute('data-node');
		if (bar && nodeBy.has(bar)) return { label: label(bar), keys: [bar], job: null };
		const card = cardKey(el);
		if (card?.startsWith('member:') && jobByKey.has(card.slice(7))) {
			const r = jobByKey.get(card.slice(7))!;
			return { label: r.label, keys: keysUnder(r), job: r };
		}
		if (card && nodeBy.has(card)) return { label: label(card), keys: [card], job: null };
		return null;
	}

	/** On something already selected, a right-click names the whole selection. */
	function targetOf(el: Element): Target | null {
		const t = rawTarget(el);
		if (!t) return null;
		const sel = new Set(selected);
		if (sel.size > 1 && t.keys.length && t.keys.every((k) => sel.has(k))) return { label: plural(sel.size, 'selected node'), keys: [...sel], job: null };
		return t;
	}

	function oncontextmenu(e: MouseEvent) {
		const t = targetOf(e.target as Element);
		if (!t) return;
		e.preventDefault();
		barMenu = false;
		menu = { x: Math.min(e.clientX, innerWidth - 260), y: Math.min(e.clientY, innerHeight - 300), target: t, choices: rerunnable(t.keys) ? rerunChoices(t.keys, nodes, edges) : [] };
	}

	/** Where a Shift range starts: the line last clicked, in the same list. */
	let anchor: Element | null = null;
	const LINE = '[data-row], [data-node]';

	/**
	 * Ctrl/⌘ and click toggles a line or card into the selection; Shift and click selects every line from the last
	 * one clicked to this one. A plain click is left to the page, as before. Caught before the page's own handlers.
	 */
	function onclickcapture(e: MouseEvent) {
		const el = e.target as Element;
		if (el.closest('button, input, a, [role="menu"]')) return;
		const line = el.closest(LINE);
		const mod = e.ctrlKey || e.metaKey;
		if (!mod && !e.shiftKey) {
			if (line) anchor = line;
			return;
		}
		const t = rawTarget(el);
		if (!t || !t.keys.length) return;
		e.preventDefault();
		e.stopPropagation();
		if (e.shiftKey && line && anchor && anchor.isConnected && anchor !== line) {
			const list = line.parentElement?.closest('[role="tree"], [role="grid"], .gantt, .tree') ?? document;
			const all = [...list.querySelectorAll(LINE)];
			const [a, b] = [all.indexOf(anchor), all.indexOf(line)].sort((x, y) => x - y);
			if (a >= 0) {
				const keys = new Set<string>();
				for (const l of all.slice(a, b + 1)) for (const k of rawTarget(l)?.keys ?? []) keys.add(k);
				onselect([...keys], true);
				return;
			}
		}
		const all = t.keys.every((k) => selected.includes(k));
		onselect(t.keys, !all);
		if (line) anchor = line;
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.key !== 'Escape') return;
		if (menu || barMenu || confirm) {
			menu = null;
			barMenu = false;
			confirm = null;
			return;
		}
		if ((e.target as Element).closest('input, textarea, [contenteditable]')) return;
		if (selected.length) onclear();
	}

	// ---- the one-time hint ----
	const HINT = 'sqb-proto-multi-hint';
	let hint = $state(false);
	let shown = false;
	$effect(() => {
		if (!selected.length) {
			hint = false;
			return;
		}
		if (shown) return;
		shown = true;
		if (localStorage.getItem(HINT)) return;
		localStorage.setItem(HINT, '1');
		hint = true;
	});

	// ---- actions ----

	const close = () => ((menu = null), (barMenu = false));
	function ask(c: Confirm) {
		close();
		confirm = c;
	}
	async function confirmed() {
		const c = confirm!;
		busy = true;
		try {
			await c.go();
			confirm = null;
		} catch (e) {
			notice = e instanceof Error ? e.message : String(e);
			confirm = null;
		} finally {
			busy = false;
		}
	}
	const proto = () => app.client as unknown as ProtoClient;

	/** The node breakdown, for the dialog and the tooltip. */
	const breakdown = (c: RerunChoice) =>
		[c.unfinished && `${groupedCount(c.unfinished)} didn't succeed`, c.succeeded && (c.key === 'just_these' ? `${groupedCount(c.succeeded)} built fine` : `${groupedCount(c.succeeded)} built fine, rerun as downstream`)].filter(Boolean).join(' · ');
	const scopeText = (c: RerunChoice) => (c.key === 'unfinished_downstream' ? "What didn't succeed and everything downstream of it." : c.key === 'these_downstream' ? 'The selected nodes and everything downstream of them.' : 'Exactly the selected nodes, nothing downstream.');
	const list = (names: string[]) => (names.length < 3 ? names.join(' and ') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`);

	function rerun(c: RerunChoice) {
		if (!run) return;
		const head = `${plural(c.nodes.length, 'node')}: ${breakdown(c)}.`;
		if (!live) {
			const what = run.jobKey ?? 'this selection';
			ask({
				title: `Rerun ${plural(c.nodes.length, 'node')}?`,
				body: [`Starts a new run of ${what} · rerun of ${shortRunId(run.id)}`, `${scopeText(c)} ${head}`],
				action: 'Start rerun',
				go: async () => {
					const id = await proto().protoRerun(app.scope, run.id, c.nodes);
					await goto(to(`/runs/${id}`));
				}
			});
			return;
		}
		// A group run still going: each ended job holding chosen nodes is retried in place over its share of them.
		const share = new Map<TreeRow, string[]>();
		for (const k of c.nodes) {
			const job = jobByRun.get(nodeBy.get(k)?.runId ?? '');
			if (job) share.set(job, [...(share.get(job) ?? []), k]);
		}
		const retried = [...share].filter(([j]) => ended(j));
		const busyJobs = [...share.keys()].filter(running);
		const next = jobRows.filter(waiting).map((r) => r.label);
		const now = retried.reduce((n, [, ks]) => n + ks.length, 0);
		const body = [
			retried.length ? `Retries ${list(retried.map(([j, ks]) => `${j.label} in this run (${plural(ks.length, 'node')})`))}${next.length ? `; ${list(next)} then ${next.length === 1 ? 'continues' : 'continue'}` : ''}.` : 'None of these jobs has finished yet, so there is nothing to retry.',
			`${c.label} covers ${plural(c.nodes.length, 'node')} (${breakdown(c)})${c.nodes.length > now ? `: ${groupedCount(now)} retried now, ${groupedCount(c.nodes.length - now)} in jobs that haven't finished` : ''}.`
		];
		if (busyJobs.length) body.push(`${list(busyJobs.map((j) => j.label))} ${busyJobs.length === 1 ? 'is' : 'are'} still running and ${busyJobs.length === 1 ? "isn't" : "aren't"} retried; restart ${busyJobs.length === 1 ? 'it' : 'them'} from the job's menu.`);
		ask({
			title: retried.length === 1 ? `Retry ${retried[0][0].label} in this run?` : retried.length ? `Retry ${retried.length} jobs in this run?` : 'Nothing to retry yet',
			body,
			action: retried.length === 1 ? `Retry ${retried[0][0].label}` : 'Retry',
			go: async () => {
				for (const [j, ks] of retried) await proto().protoRetryInRun(app.scope, run.id, j.run!.jobKey!, ks);
				onrefresh();
			}
		});
		if (!retried.length) confirm = { ...confirm!, action: 'OK', go: () => {} };
	}

	function cancelJobs(jobs: TreeRow[]) {
		const names = list(jobs.map((j) => j.label));
		ask({ title: `Cancel ${names}?`, body: [`Stops ${jobs.length === 1 ? 'the job' : 'each job'} at its next safe point. Nodes still running are cancelled; the jobs that read from ${jobs.length === 1 ? 'it' : 'them'} are held back.`], action: jobs.length === 1 ? 'Cancel job' : 'Cancel jobs', danger: true, go: () => void (notice = `Prototype: would cancel ${names}.`) });
	}
	function restart(job: TreeRow) {
		ask({ title: `Restart ${job.label}?`, body: [`Stops this attempt, then starts ${job.label} again on the latest published code. The rest of the group stays on the version it started with.`], action: 'Restart', go: () => void (notice = `Prototype: would restart ${job.label} on the latest code.`) });
	}

	// The selection bar: its rerun choices, and the running jobs it can cancel.
	const selChoices = $derived(selected.length && rerunnable(selected) ? rerunChoices(selected, nodes, edges) : []);
	const selRunning = $derived([...new Set(selected.map((k) => jobByRun.get(nodeBy.get(k)?.runId ?? '')).filter((j): j is TreeRow => !!j && running(j)))]);
	const allSelected = (t: Target) => t.keys.length > 0 && t.keys.every((k) => selected.includes(k));
</script>

<svelte:window {onkeydown} />

<div class="proto" {oncontextmenu} onclickcapture={onclickcapture} role="presentation">
	{@render children()}
</div>

{#snippet choiceItems(choices: RerunChoice[])}
	{#each choices as c (c.key)}
		<button role="menuitem" title={breakdown(c)} onclick={() => rerun(c)}><span>{c.label}</span><span class="n">{groupedCount(c.nodes.length)}</span></button>
	{/each}
{/snippet}

{#if selected.length}
	<div class="sel-bar" role="toolbar" aria-label="Selected nodes" data-testid="proto-selection-bar">
		<b>{plural(selected.length, 'node')} selected</b>
		{#if selChoices.length}
			<Button size="sm" variant="default" aria-haspopup="menu" aria-expanded={barMenu} onclick={() => ((menu = null), (barMenu = !barMenu))}>Rerun…</Button>
		{/if}
		{#if selRunning.length}<Button size="sm" variant="outline" onclick={() => cancelJobs(selRunning)}>Cancel</Button>{/if}
		<span class="div"></span>
		{#if plan}<Button size="sm" variant="ghost" href={to(plan)} data-testid="open-in-plan">Open in Plan…</Button>{/if}
		<Button size="sm" variant="ghost" onclick={() => onlog([...selected])}>Show in log</Button>
		<Button size="sm" variant="ghost" onclick={onclear} title="Esc">Clear</Button>
		{#if hint}<span class="hint" data-testid="proto-hint">Ctrl/⌘-click to select more</span>{/if}
	</div>
	{#if barMenu}
		<button class="scrim" aria-label="Close menu" onclick={close}></button>
		<div class="menu bar-menu" role="menu" data-testid="proto-bar-menu">
			<div class="group">Rerun {live && group ? 'in this run' : 'as a new run'}</div>
			{@render choiceItems(selChoices)}
		</div>
	{/if}
{/if}

{#if menu}
	{@const t = menu.target}
	<button class="scrim" aria-label="Close menu" onclick={close} oncontextmenu={(e) => (e.preventDefault(), close())}></button>
	<div class="menu" role="menu" style="left: {menu.x}px; top: {menu.y}px" data-testid="proto-menu">
		<div class="head">{t.label}<span>{plural(t.keys.length, 'node')}</span></div>
		<button role="menuitem" onclick={() => (onselect(t.keys, !allSelected(t)), close())}>{allSelected(t) ? 'Remove from selection' : 'Add to selection'}</button>
		<button role="menuitem" onclick={() => (onlog(t.keys), close())}>Show in log</button>
		{#if menu.choices.length}
			<div class="sep"></div>
			<div class="group">Rerun {live && group ? 'in this run' : 'as a new run'}</div>
			{@render choiceItems(menu.choices)}
		{/if}
		{#if t.job && running(t.job)}
			{@const job = t.job}
			<div class="sep"></div>
			<button role="menuitem" onclick={() => cancelJobs([job])}>Cancel job…</button>
			<button role="menuitem" title={RESTART_TIP} onclick={() => restart(job)}>Restart…</button>
		{/if}
	</div>
{/if}

{#if confirm}
	<div class="backdrop" role="presentation">
		<div class="dialog" role="alertdialog" aria-modal="true" aria-label={confirm.title} data-testid="proto-confirm">
			<h3>{confirm.title}</h3>
			{#each confirm.body as line, i (i)}<p class:lead={i === 0}>{line}</p>{/each}
			<div class="actions">
				<Button variant="ghost" onclick={() => (confirm = null)}>Back</Button>
				<Button variant={confirm.danger ? 'destructive' : 'default'} disabled={busy} onclick={confirmed}>{confirm.action}</Button>
			</div>
		</div>
	</div>
{/if}

{#if notice}
	<div class="notice" role="status">
		<span>{notice}</span>
		<Button variant="ghost" size="sm" onclick={() => (notice = null)}>OK</Button>
	</div>
{/if}

<style>
	/* Corners come from the theme's --radius, like the rest of the app. */
	.proto {
		display: contents;
	}
	.sel-bar {
		position: fixed;
		bottom: 18px;
		left: 50%;
		z-index: 40;
		display: flex;
		width: max-content;
		max-width: calc(100vw - 16px);
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 6px;
		padding: 6px 8px 6px 12px;
		transform: translateX(-50%);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: 0 6px 24px rgb(0 0 0 / 0.18);
		font-size: 13px;
	}
	.sel-bar b {
		margin-right: 4px;
		font-weight: 600;
	}
	.sel-bar .div {
		width: 1px;
		height: 18px;
		margin: 0 2px;
		background: var(--border);
	}
	.hint {
		padding-left: 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.n {
		margin-left: 12px;
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 49;
		cursor: default;
	}
	.menu {
		position: fixed;
		z-index: 50;
		width: 240px;
		padding: 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		color: var(--popover-foreground);
		box-shadow: 0 8px 28px rgb(0 0 0 / 0.22);
		font-size: 13px;
	}
	.bar-menu {
		bottom: 66px;
		left: 50%;
		transform: translateX(-50%);
	}
	.menu .head {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		padding: 6px 8px;
		font-weight: 600;
	}
	.menu .head span,
	.menu .group {
		color: var(--muted-foreground);
		font-weight: 400;
	}
	.menu .group {
		padding: 4px 8px 2px;
		font-size: 11.5px;
	}
	.menu button {
		display: flex;
		width: 100%;
		justify-content: space-between;
		padding: 6px 8px;
		border-radius: var(--radius);
		text-align: left;
	}
	.menu button:hover,
	.menu button:focus-visible {
		background: var(--accent);
		outline: none;
	}
	.sep {
		height: 1px;
		margin: 4px 0;
		background: var(--border);
	}
	.backdrop {
		position: fixed;
		inset: 0;
		z-index: 60;
		display: grid;
		place-items: center;
		background: rgb(0 0 0 / 0.35);
	}
	.dialog {
		width: min(460px, calc(100vw - 32px));
		padding: 18px 18px 14px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		color: var(--popover-foreground);
	}
	.dialog h3 {
		margin: 0 0 8px;
		font-size: 15px;
		font-weight: 600;
	}
	.dialog p {
		margin: 0 0 8px;
		color: var(--muted-foreground);
		font-size: 13px;
		line-height: 1.5;
	}
	.dialog p.lead {
		color: var(--popover-foreground);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 14px;
	}
	.notice {
		position: fixed;
		right: 20px;
		bottom: 20px;
		z-index: 61;
		display: flex;
		align-items: center;
		gap: 10px;
		max-width: min(440px, calc(100vw - 40px));
		padding: 8px 8px 8px 14px;
		border: 1px solid var(--border);
		border-left: 3px solid var(--primary);
		border-radius: var(--radius);
		background: var(--popover);
		font-size: 13px;
	}
</style>
