<script lang="ts">
	// Prototype only, never on main: the run page's right-click menu, multi-select with Ctrl/⌘ and Shift, the
	// selection bar, and one Rerun behind a confirmation. On a group run still going, Rerun reruns the chosen jobs in
	// place: a running job is stopped first and reruns on the latest code, keeping only built nodes nobody picked.
	// On an ended run it starts a new run, linked as its rerun, and opens it. Cancel says what it would send.
	import { goto } from '$app/navigation';
	import ChevronUpIcon from '@lucide/svelte/icons/chevron-up';
	import ListIcon from '@lucide/svelte/icons/list';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '$lib/components/ui/button/button.svelte';
	import type { Run, RunEdge, RunNode } from '$lib/api';
	import { groupedCount, plural } from '$lib/format/plural';
	import { shortRunId } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { isActiveRun } from '$lib/status';
	import { keysUnder, type TreeRow } from './utils/run-tree';
	import { rerunChoices, type RerunChoice } from './utils/rerun-choices';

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
		/** Reads the run again, after a rerun inside it. */
		onrefresh: () => void;
		children: import('svelte').Snippet;
	} = $props();

	/** What a right-click landed on: some nodes, a label for them, a count when it adds something, and the job row. */
	type Target = { label: string; count: number | null; keys: string[]; job: TreeRow | null };
	type Confirm = { title: string; body: string[]; action: string; danger?: boolean; go: () => Promise<void> | void };
	type ProtoClient = {
		protoRerun(scope: unknown, sourceRunId: string, nodes: string[]): Promise<string>;
		protoRetryInRun(scope: unknown, groupRunId: string, jobKey: string, nodes: string[]): Promise<string>;
		protoStopAndRerun(scope: unknown, groupRunId: string, jobKey: string, nodes: string[]): Promise<string>;
	};
	/** One job's share of a rerun inside a running group: stopped first when it is running. */
	type Step = { job: TreeRow; nodes: string[]; stop: boolean; runningNodes: number };

	const MOD = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl';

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
	const inRun = $derived(live && group);
	const running = (r: TreeRow | null) => !!r?.run && ['launched', 'running', 'unresponsive'].includes(r.run.status);
	const waiting = (r: TreeRow) => r.run?.status === 'queued';
	const ended = (r: TreeRow) => !!r.run && !isActiveRun(r.run.status);
	const built = (s: RunNode['status']) => s === 'success' || s === 'warn';
	const jobOf = (key: string) => jobByRun.get(nodeBy.get(key)?.runId ?? '') ?? null;
	const jobsIn = (keys: readonly string[]) => [...new Set(keys.map(jobOf).filter((j): j is TreeRow => !!j))];
	/** Rerun applies to an ended run, and inside a group run still going; a single job still running only cancels. */
	const canRerun = $derived(!!run && (!live || group));

	/** The rerun choices for some nodes. Inside a running group, From failure counts only jobs that have ended. */
	function choicesFor(keys: readonly string[]): RerunChoice[] {
		if (!canRerun || !keys.length) return [];
		if (!inRun) return rerunChoices(keys, nodes, edges);
		const jobs = jobsIn(keys);
		if (!jobs.some((j) => ended(j) || running(j))) return [];
		const rest = rerunChoices(keys, nodes, edges).filter((c) => c.key !== 'unfinished_downstream');
		const endedKeys = keys.filter((k) => {
			const j = jobOf(k);
			return !!j && ended(j);
		});
		const failure = endedKeys.length ? rerunChoices(endedKeys, nodes, edges).find((c) => c.key === 'unfinished_downstream') : undefined;
		return failure ? [failure, ...rest] : rest;
	}

	/** The section's heading: inside a running group it says when Rerun stops running jobs first. */
	function heading(keys: readonly string[]): string {
		if (!inRun) return 'Rerun';
		const jobs = jobsIn(keys);
		const stops = jobs.filter(running);
		if (!stops.length) return 'Rerun';
		if (stops.length === 1 && jobs.every((j) => j === stops[0] || waiting(j))) return 'Rerun (stops this job first)';
		return `Rerun (stops ${plural(stops.length, 'running job')} first)`;
	}

	let menu = $state<{ x: number; y: number; target: Target; choices: RerunChoice[]; heading: string; only?: boolean } | null>(null);
	let barMenu = $state<{ left: number; bottom: number } | null>(null);
	let confirm = $state<Confirm | null>(null);
	let notice = $state<string | null>(null);
	let busy = $state(false);
	let menuEl = $state<HTMLElement | null>(null);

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
			const keys = keysUnder(r);
			return { label: r.label, count: r.kind === 'node' ? null : keys.length, keys, job: r.kind === 'job' ? r : null };
		}
		const bar = el.closest('[data-node]')?.getAttribute('data-node');
		if (bar && nodeBy.has(bar)) return { label: label(bar), count: null, keys: [bar], job: null };
		const card = cardKey(el);
		if (card?.startsWith('member:') && jobByKey.has(card.slice(7))) {
			const r = jobByKey.get(card.slice(7))!;
			const keys = keysUnder(r);
			return { label: r.label, count: keys.length, keys, job: r };
		}
		if (card && nodeBy.has(card)) return { label: label(card), count: null, keys: [card], job: null };
		return null;
	}

	/** On something already selected, a right-click names the whole selection. */
	function targetOf(el: Element): Target | null {
		const t = rawTarget(el);
		if (!t) return null;
		const sel = new Set(selected);
		if (sel.size > 1 && t.keys.length && t.keys.every((k) => sel.has(k))) return { label: `${plural(sel.size, 'node')} selected`, count: null, keys: [...sel], job: null };
		return t;
	}

	function oncontextmenu(e: MouseEvent) {
		const t = targetOf(e.target as Element);
		if (!t) return;
		e.preventDefault();
		barMenu = null;
		menu = { x: Math.min(e.clientX, innerWidth - 300), y: Math.min(e.clientY, innerHeight - 320), target: t, choices: choicesFor(t.keys), heading: heading(t.keys) };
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
		const line = el.closest(LINE);
		// A tick box's click starts the next Shift range too, as a click on its line does.
		if (el.closest('button, input, a, [role="menu"]')) {
			if (line && el.closest('input[type="checkbox"]') && !e.shiftKey) anchor = line;
			return;
		}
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
			close();
			confirm = null;
			return;
		}
		if ((e.target as Element).closest('input, textarea, [contenteditable]')) return;
		if (selected.length) onclear();
	}

	/** Arrow keys, Home and End move between a menu's items, as in any menu. */
	function menuKeys(e: KeyboardEvent) {
		const items = [...(menuEl?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
		if (!items.length) return;
		const at = items.indexOf(document.activeElement as HTMLElement);
		const go = (i: number) => (e.preventDefault(), items[(i + items.length) % items.length].focus());
		if (e.key === 'ArrowDown') go(at + 1);
		else if (e.key === 'ArrowUp') go(at < 0 ? items.length - 1 : at - 1);
		else if (e.key === 'Home') go(0);
		else if (e.key === 'End') go(items.length - 1);
	}
	// An opened menu takes focus itself, so the arrow keys work at once without marking an item before they move.
	$effect(() => {
		if ((menu || barMenu) && menuEl) menuEl.focus({ preventScroll: true });
	});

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

	function close() {
		menu = null;
		barMenu = null;
	}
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

	/** The node breakdown, for the tooltip and the dialog. */
	const breakdown = (c: RerunChoice) =>
		[c.unfinished && `${groupedCount(c.unfinished)} didn't succeed`, c.succeeded && (c.key === 'just_these' ? `${groupedCount(c.succeeded)} built fine` : `${groupedCount(c.succeeded)} built fine, rerun as downstream`)].filter(Boolean).join(' · ');
	const list = (names: string[]) => (names.length < 3 ? names.join(' and ') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`);

	/**
	 * Each job's share of a rerun inside a running group. An ended job reruns the chosen nodes. A running job is
	 * stopped and reruns the chosen nodes plus every node it hadn't built, keeping only built nodes nobody chose.
	 * Jobs that haven't started run as planned.
	 */
	function stepsOf(c: RerunChoice): { steps: Step[]; planned: number } {
		const share = new Map<TreeRow, string[]>();
		for (const k of c.nodes) {
			const j = jobOf(k);
			if (j) share.set(j, [...(share.get(j) ?? []), k]);
		}
		const steps: Step[] = [];
		let planned = 0;
		for (const [job, keys] of share) {
			if (ended(job)) steps.push({ job, nodes: keys, stop: false, runningNodes: 0 });
			else if (running(job)) {
				const mine = nodes.filter((n) => n.runId === job.runId);
				const picked = new Set(keys);
				const again = mine.filter((n) => picked.has(n.nodeKey) || !built(n.status)).map((n) => n.nodeKey);
				steps.push({ job, nodes: again, stop: true, runningNodes: mine.filter((n) => n.status === 'running').length });
			} else planned += keys.length;
		}
		return { steps, planned };
	}

	function rerun(c: RerunChoice) {
		if (!run) return;
		if (!inRun) {
			ask({
				title: `Rerun ${plural(c.nodes.length, 'node')}?`,
				body: [`Starts a new run of ${run.jobKey ?? 'this selection'} · rerun of ${shortRunId(run.id)}.`, `${c.label}: ${breakdown(c)}.`],
				action: 'Start rerun',
				go: async () => {
					const id = await proto().protoRerun(app.scope, run.id, c.nodes);
					await goto(to(`/runs/${id}`));
				}
			});
			return;
		}
		const { steps, planned } = stepsOf(c);
		const stops = steps.filter((s) => s.stop);
		const retries = steps.filter((s) => !s.stop);
		const total = steps.reduce((n, s) => n + s.nodes.length, 0);
		if (!steps.length) {
			ask({ title: 'Nothing to rerun yet', body: [`${plural(planned, 'node')} ${planned === 1 ? 'is' : 'are'} in jobs that haven't started; they run as planned.`], action: 'OK', go: () => {} });
			return;
		}
		const body: string[] = [];
		if (stops.length) {
			const named = stops.map((s) => (s.runningNodes ? `${s.job.label} (${plural(s.runningNodes, 'node')} running)` : s.job.label));
			body.push(`Stops ${list(named)} and reruns ${plural(stops.reduce((n, s) => n + s.nodes.length, 0), 'node')} on the latest code in this run. Built nodes you didn't select are kept.`);
		}
		if (retries.length) body.push(`${stops.length ? 'Also reruns' : 'Reruns'} ${list(retries.map((s) => `${s.job.label} (${plural(s.nodes.length, 'node')})`))} in this run.`);
		const next = jobRows.filter(waiting).map((r) => r.label);
		const after = [next.length && `${list(next)} then ${next.length === 1 ? 'continues' : 'continue'}.`, planned && `${plural(planned, 'selected node')} in jobs that haven't started ${planned === 1 ? 'runs' : 'run'} as planned.`].filter(Boolean);
		if (after.length) body.push(after.join(' '));
		ask({
			title: `Rerun ${plural(total, 'node')} in this run?`,
			body,
			action: stops.length ? 'Stop and rerun' : steps.length === 1 ? `Rerun ${steps[0].job.label}` : 'Rerun',
			danger: stops.length > 0,
			go: async () => {
				for (const s of steps) {
					const key = s.job.run!.jobKey!;
					if (s.stop) await proto().protoStopAndRerun(app.scope, run.id, key, s.nodes);
					else await proto().protoRetryInRun(app.scope, run.id, key, s.nodes);
				}
				onrefresh();
			}
		});
	}

	function cancelJobs(jobs: TreeRow[]) {
		const names = list(jobs.map((j) => j.label));
		ask({ title: `Cancel ${names}?`, body: [`Stops ${jobs.length === 1 ? 'the job' : 'each job'} at its next safe point. Nodes still running are cancelled; the jobs that read from ${jobs.length === 1 ? 'it' : 'them'} are held back.`], action: jobs.length === 1 ? 'Cancel job' : 'Cancel jobs', danger: true, go: () => void (notice = `Prototype: would cancel ${names}.`) });
	}

	// The selection bar: its rerun choices, and the running jobs it can cancel.
	const selChoices = $derived(choicesFor(selected));
	const selHeading = $derived(heading(selected));
	const selRunning = $derived(jobsIn(selected).filter(running));
	const allSelected = (t: Target) => t.keys.length > 0 && t.keys.every((k) => selected.includes(k));

	/** Prototype: the job panel's Rerun button offers what the job's right-click menu offers, by the same rules. */
	export function jobHasRerun(job: TreeRow): boolean {
		return choicesFor(keysUnder(job)).length > 0;
	}
	export function openJobRerun(job: TreeRow, el: HTMLElement) {
		const keys = keysUnder(job);
		const r = el.getBoundingClientRect();
		barMenu = null;
		menu = { x: Math.max(8, Math.min(r.left, innerWidth - 300)), y: r.bottom + 4, target: { label: job.label, count: keys.length, keys, job }, choices: choicesFor(keys), heading: heading(keys), only: true };
	}

	function openBarMenu(e: MouseEvent) {
		if (barMenu) return close();
		menu = null;
		const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
		barMenu = { left: r.left, bottom: innerHeight - r.top + 6 };
	}
</script>

<svelte:window {onkeydown} />

<div class="proto" {oncontextmenu} onclickcapture={onclickcapture} role="presentation">
	{@render children()}
</div>

{#snippet rerunSection(title: string, choices: RerunChoice[])}
	<div class="group">{title}</div>
	{#each choices as c (c.key)}
		<button class="item" role="menuitem" title={breakdown(c)} onclick={() => rerun(c)}>
			<RotateCcwIcon class="ico" size={14} /><span>{c.label}</span><span class="aside">{groupedCount(c.nodes.length)}</span>
		</button>
	{/each}
{/snippet}

{#if selected.length}
	<div class="sel-bar surface" role="toolbar" aria-label="Selected nodes" data-testid="proto-selection-bar">
		<span class="count"><b>{groupedCount(selected.length)}</b> {selected.length === 1 ? 'node' : 'nodes'} selected</span>
		{#if selChoices.length}
			<Button size="sm" variant="default" aria-haspopup="menu" aria-expanded={!!barMenu} onclick={openBarMenu}><RotateCcwIcon />Rerun<ChevronUpIcon class="chev" /></Button>
		{/if}
		{#if selRunning.length}<Button size="sm" variant="destructive" onclick={() => cancelJobs(selRunning)}><XIcon />Cancel {selRunning.length === 1 ? 'job' : `${selRunning.length} jobs`}</Button>{/if}
		<span class="div"></span>
		{#if plan}<Button size="sm" variant="ghost" href={to(plan)} data-testid="open-in-plan">Open in Plan…</Button>{/if}
		<Button size="sm" variant="ghost" onclick={() => onlog([...selected])}><ListIcon />Show in log</Button>
		<Button size="sm" variant="ghost" onclick={onclear}>Clear<kbd>Esc</kbd></Button>
		{#if hint}<span class="hint" data-testid="proto-hint">{MOD}-click to select more</span>{/if}
	</div>
	{#if barMenu}
		<button class="scrim" aria-label="Close menu" tabindex="-1" onclick={close}></button>
		<div class="menu surface" role="menu" tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} style="left: {barMenu.left}px; bottom: {barMenu.bottom}px" data-testid="proto-bar-menu">
			{@render rerunSection(selHeading, selChoices)}
		</div>
	{/if}
{/if}

{#if menu}
	{@const t = menu.target}
	<button class="scrim" aria-label="Close menu" tabindex="-1" onclick={close} oncontextmenu={(e) => (e.preventDefault(), close())}></button>
	<div class="menu surface" role="menu" tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} style="left: {menu.x}px; top: {menu.y}px" data-testid="proto-menu">
		{#if menu.only}
			{@render rerunSection(menu.heading, menu.choices)}
		{:else}
		<div class="head"><span class="name">{t.label}</span>{#if t.count !== null}<span class="aside">{plural(t.count, 'node')}</span>{/if}</div>
		<button class="item" role="menuitem" onclick={() => (onselect(t.keys, !allSelected(t)), close())}>
			{#if allSelected(t)}<MinusIcon class="ico" size={14} /><span>Remove from selection</span>{:else}<PlusIcon class="ico" size={14} /><span>Add to selection</span>{/if}<kbd class="aside">{MOD}-click</kbd>
		</button>
		<button class="item" role="menuitem" onclick={() => (onlog(t.keys), close())}><ListIcon class="ico" size={14} /><span>Show in log</span></button>
		{#if menu.choices.length}
			<div class="sep"></div>
			{@render rerunSection(menu.heading, menu.choices)}
		{/if}
		{#if t.job && running(t.job)}
			{@const job = t.job}
			<div class="sep"></div>
			<button class="item danger" role="menuitem" onclick={() => cancelJobs([job])}><XIcon class="ico" size={14} /><span>Cancel job…</span></button>
		{/if}
		{/if}
	</div>
{/if}

{#if confirm}
	<div class="backdrop" role="presentation">
		<div class="dialog surface" role="alertdialog" aria-modal="true" aria-label={confirm.title} data-testid="proto-confirm">
			<h3>{confirm.title}</h3>
			{#each confirm.body as line, i (i)}<p class:lead={i === 0}>{line}</p>{/each}
			<div class="actions">
				<Button size="sm" variant="ghost" onclick={() => (confirm = null)}>Back</Button>
				<Button size="sm" variant={confirm.danger ? 'destructive' : 'default'} disabled={busy} onclick={confirmed}>{confirm.action}</Button>
			</div>
		</div>
	</div>
{/if}

{#if notice}
	<div class="notice surface" role="status">
		<span>{notice}</span>
		<Button variant="ghost" size="sm" onclick={() => (notice = null)}>OK</Button>
	</div>
{/if}

<style>
	/* Square corners from the theme's --radius. The surfaces sit one step above the page: a crisp border and a real shadow. */
	.proto {
		display: contents;
	}
	.surface {
		--m-bg: var(--popover);
		--m-border: color-mix(in srgb, var(--foreground) 15%, transparent);
		--m-hover: color-mix(in srgb, var(--foreground) 6%, transparent);
		--m-line: color-mix(in srgb, var(--foreground) 8%, transparent);
		--m-shadow: 0 1px 2px rgb(16 24 40 / 0.06), 0 8px 24px rgb(16 24 40 / 0.12);
		border: 1px solid var(--m-border);
		border-radius: var(--radius);
		background: var(--m-bg);
		color: var(--popover-foreground);
		box-shadow: var(--m-shadow);
	}
	:global(.dark) .surface {
		--m-bg: var(--sb-surface-high);
		--m-border: color-mix(in srgb, var(--foreground) 13%, transparent);
		--m-hover: color-mix(in srgb, var(--foreground) 8%, transparent);
		--m-line: color-mix(in srgb, var(--foreground) 9%, transparent);
		--m-shadow: 0 1px 2px rgb(0 0 0 / 0.4), 0 12px 32px rgb(0 0 0 / 0.55);
	}

	/* ---- the menu ---- */
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 49;
		cursor: default;
	}
	.menu {
		position: fixed;
		z-index: 50;
		width: max-content;
		min-width: 200px;
		max-width: 320px;
		padding: 4px 0;
		font-size: 13px;
		outline: none;
	}
	.menu .head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 24px;
		padding: 4px 12px 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.menu .head .name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.menu .group {
		padding: 6px 12px 2px;
		color: var(--muted-foreground);
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	.menu .item {
		display: grid;
		width: calc(100% - 8px);
		height: 28px;
		grid-template-columns: 16px 1fr auto;
		align-items: center;
		gap: 8px;
		margin: 0 4px;
		padding: 0 8px;
		border-radius: var(--radius);
		color: var(--popover-foreground);
		text-align: left;
		white-space: nowrap;
		outline: none;
	}
	.menu .item :global(.ico) {
		color: var(--muted-foreground);
	}
	.menu .item:hover,
	.menu .item:focus-visible {
		background: var(--m-hover);
	}
	.menu .item:focus-visible {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ring) 55%, transparent);
	}
	.menu .item:hover :global(.ico),
	.menu .item:focus-visible :global(.ico) {
		color: var(--popover-foreground);
	}
	.menu .danger,
	.menu .danger :global(.ico),
	.menu .danger:hover :global(.ico),
	.menu .danger:focus-visible :global(.ico) {
		color: var(--sb-error);
	}
	.menu .danger:hover,
	.menu .danger:focus-visible {
		background: color-mix(in srgb, var(--sb-error) 10%, transparent);
	}
	.aside {
		padding-left: 16px;
		color: var(--muted-foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		text-align: right;
	}
	kbd {
		font-family: inherit;
	}
	kbd.aside {
		font-size: 11.5px;
	}
	.sep {
		height: 1px;
		margin: 4px 0;
		background: var(--m-line);
	}

	/* ---- the selection bar ---- */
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
		gap: 4px;
		padding: 5px 6px 5px 12px;
		transform: translateX(-50%);
		font-size: 13px;
	}
	.sel-bar .count {
		margin-right: 6px;
		color: var(--muted-foreground);
	}
	.sel-bar .count b {
		color: var(--popover-foreground);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.sel-bar :global(.chev) {
		margin-left: -2px;
		opacity: 0.7;
	}
	.sel-bar kbd {
		margin-left: 2px;
		padding: 0 4px;
		border: 1px solid var(--m-line);
		border-radius: var(--radius);
		color: var(--muted-foreground);
		font-size: 11px;
		line-height: 16px;
	}
	.sel-bar .div {
		width: 1px;
		height: 18px;
		margin: 0 4px;
		background: var(--m-line);
	}
	.hint {
		padding: 0 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}

	/* ---- the confirm dialog ---- */
	.backdrop {
		position: fixed;
		inset: 0;
		z-index: 60;
		display: grid;
		place-items: center;
		background: rgb(16 24 40 / 0.28);
	}
	:global(.dark) .backdrop {
		background: rgb(0 0 0 / 0.5);
	}
	.dialog {
		width: min(440px, calc(100vw - 32px));
		padding: 16px 16px 12px;
	}
	.dialog h3 {
		margin: 0 0 8px;
		font-size: 14px;
		font-weight: 600;
	}
	.dialog p {
		margin: 0 0 6px;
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
		gap: 6px;
		margin: 14px -4px 0 0;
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
		padding: 6px 6px 6px 12px;
		border-left: 3px solid var(--primary);
		font-size: 13px;
	}
</style>
