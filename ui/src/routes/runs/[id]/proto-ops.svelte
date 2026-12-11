<script lang="ts">
	// Prototype only, never on main: a right-click menu on the run page's tree rows and graph cards, the rerun
	// choices with their counts, and cancel, retry and restart on a running job, each behind a confirmation.
	// Nothing is sent: a confirmed action says what it would send.
	import Button from '$lib/components/ui/button/button.svelte';
	import type { RunEdge, RunNode } from '$lib/api';
	import { groupedCount, plural } from '$lib/format/plural';
	import { keysUnder, type TreeRow } from './utils/run-tree';
	import { rerunChoices, type RerunChoice } from './utils/rerun-choices';

	let {
		tree,
		nodes,
		edges,
		selected,
		onselect,
		onclear,
		onlog,
		children
	}: {
		tree: readonly TreeRow[];
		nodes: readonly RunNode[];
		edges: readonly RunEdge[];
		/** The node keys the selection holds. */
		selected: readonly string[];
		/** Adds the keys to the selection, or takes them out. */
		onselect: (keys: string[], on: boolean) => void;
		onclear: () => void;
		/** Narrows the log to these nodes. */
		onlog: (keys: string[]) => void;
		children: import('svelte').Snippet;
	} = $props();

	/** What a right-click landed on: some nodes, named, and the job row when it was one. */
	type Target = { label: string; keys: string[]; job: TreeRow | null };
	type Confirm = { title: string; body: string; action: string; danger?: boolean; sends: string };

	const rows = $derived.by(() => {
		const out = new Map<string, TreeRow>();
		const walk = (r: TreeRow) => {
			out.set(r.id, r);
			for (const c of r.children) walk(c);
		};
		tree.forEach(walk);
		return out;
	});
	const jobRows = $derived(new Map(tree.filter((r) => r.kind === 'job' && r.run?.jobKey).map((r) => [r.run!.jobKey!, r])));
	const nodeKeys = $derived(new Set(nodes.map((n) => n.nodeKey)));
	const label = (key: string) => key.replace(/^[a-z_]+:/, '');

	let menu = $state<{ x: number; y: number; target: Target; choices: RerunChoice[] } | null>(null);
	let confirm = $state<Confirm | null>(null);
	let notice = $state<string | null>(null);

	/** The target a right-click names: a tree row or a graph card; on something already selected, the whole selection. */
	function targetOf(el: Element): Target | null {
		const row = el.closest('[data-row]')?.getAttribute('data-row');
		// A group graph's job cards are `member:<job>`; its node cards are the node's key, maybe after a kind of card.
		const rawCard = el.closest('.svelte-flow__node')?.getAttribute('data-id') ?? null;
		const card = rawCard?.startsWith('member:') ? rawCard.slice('member:'.length) : rawCard && !nodeKeys.has(rawCard) ? rawCard.replace(/^[a-z]+:(?=[a-z_]+:)/, '') : rawCard;
		let t: Target | null = null;
		if (row && rows.has(row)) {
			const r = rows.get(row)!;
			t = { label: r.label, keys: keysUnder(r), job: r.kind === 'job' ? r : null };
		} else if (card && nodeKeys.has(card)) t = { label: label(card), keys: [card], job: null };
		else if (card && jobRows.has(card)) {
			const r = jobRows.get(card)!;
			t = { label: r.label, keys: keysUnder(r), job: r };
		}
		if (!t) return null;
		const sel = new Set(selected);
		if (sel.size > 1 && t.keys.length && t.keys.every((k) => sel.has(k))) return { label: plural(sel.size, 'selected node'), keys: [...sel], job: null };
		return t;
	}

	function oncontextmenu(e: MouseEvent) {
		const t = targetOf(e.target as Element);
		if (!t) return;
		e.preventDefault();
		menu = { x: Math.min(e.clientX, innerWidth - 320), y: Math.min(e.clientY, innerHeight - 360), target: t, choices: rerunChoices(t.keys, nodes, edges) };
	}

	const close = () => (menu = null);
	function ask(c: Confirm) {
		menu = null;
		confirm = c;
	}
	function done() {
		notice = `Prototype: would send ${confirm!.sends}`;
		confirm = null;
	}
	const countText = (c: RerunChoice) => [c.unfinished && `${groupedCount(c.unfinished)} didn't succeed`, (c.key === 'just_these' ? c.succeeded && `${groupedCount(c.succeeded)} built fine` : `${groupedCount(c.succeeded)} built fine, rerun as downstream`)].filter(Boolean).join(' · ');
	function rerun(t: Target, c: RerunChoice) {
		ask({
			title: `Rerun ${plural(c.nodes.length, 'node')}?`,
			body: c.key === 'just_these' ? `Reruns exactly ${t.label}, nothing downstream. ${countText(c)}.` : `Reruns what didn't succeed in ${t.label} and everything downstream of it in this run. ${countText(c)}.`,
			action: `Rerun ${groupedCount(c.nodes.length)}`,
			sends: `a new run of ${plural(c.nodes.length, 'node')} (${c.key === 'just_these' ? 'just these' : "what didn't succeed + downstream"}).`
		});
	}
	const running = (r: TreeRow | null) => !!r?.run && ['launched', 'running', 'unresponsive'].includes(r.run.status);

	// The selection bar's rerun choices, for what is ticked.
	const selChoices = $derived(selected.length ? rerunChoices(selected, nodes, edges) : []);
	const allSelected = (t: Target) => t.keys.length > 0 && t.keys.every((k) => selected.includes(k));
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && (close(), (confirm = null))} />

<div class="proto" {oncontextmenu} role="presentation">
	{@render children()}
</div>

{#if selected.length}
	<div class="sel-bar" role="toolbar" aria-label="Selected nodes" data-testid="proto-selection-bar">
		<b>{plural(selected.length, 'node')} selected</b>
		{#each selChoices as c (c.key)}
			<Button size="sm" variant={c.key === 'unfinished_downstream' ? 'default' : 'outline'} onclick={() => rerun({ label: plural(selected.length, 'selected node'), keys: [...selected], job: null }, c)}>
				Rerun: {c.label} <span class="n">{groupedCount(c.nodes.length)}</span>
			</Button>
		{/each}
		<Button size="sm" variant="ghost" onclick={() => onlog([...selected])}>Show in log</Button>
		<Button size="sm" variant="ghost" onclick={onclear}>Clear</Button>
	</div>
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
			<div class="group">Rerun</div>
			{#each menu.choices as c (c.key)}
				<button role="menuitem" onclick={() => rerun(t, c)}>
					<span class="row"><span>{c.label}{c.key === 'unfinished_downstream' ? ' (default)' : ''}</span><span class="n">{groupedCount(c.nodes.length)}</span></span>
					<small>{countText(c)}</small>
				</button>
			{/each}
		{/if}
		{#if t.job}
			{@const job = t.job}
			<div class="sep"></div>
			<div class="group">Job {job.label}</div>
			{#if running(job)}
				<button role="menuitem" onclick={() => ask({ title: `Cancel ${job.label}?`, body: `Stops the job at its next safe point. Nodes still running are cancelled; the jobs that read from it are held back.`, action: 'Cancel job', danger: true, sends: `a cancel for ${job.label}.` })}>Cancel job…</button>
				<button role="menuitem" onclick={() => ask({ title: `Retry ${job.label}?`, body: `Cancels this attempt, then starts the job again on the same code version inside this group run. Nodes it already built are built again.`, action: 'Retry job', sends: `a retry of ${job.label} on the same version.` })}>Retry job…</button>
				<button role="menuitem" onclick={() => ask({ title: `Restart ${job.label} on the latest code?`, body: `Cancels this attempt, then starts the job again on the newest published version. The rest of the group stays on the version it started with.`, action: 'Restart on latest', sends: `a restart of ${job.label} on the newest version.` })}>Restart on latest code…</button>
			{:else}
				<div class="quiet">Not running: cancel, retry and restart apply to a running job.</div>
			{/if}
		{/if}
	</div>
{/if}

{#if confirm}
	<div class="backdrop" role="presentation">
		<div class="dialog" role="alertdialog" aria-modal="true" aria-label={confirm.title} data-testid="proto-confirm">
			<h3>{confirm.title}</h3>
			<p>{confirm.body}</p>
			<div class="actions">
				<Button variant="ghost" onclick={() => (confirm = null)}>Back</Button>
				<Button variant={confirm.danger ? 'destructive' : 'default'} onclick={done}>{confirm.action}</Button>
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
		gap: 8px;
		padding: 8px 10px 8px 14px;
		transform: translateX(-50%);
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--popover);
		box-shadow: 0 6px 24px rgb(0 0 0 / 0.18);
		font-size: 13px;
	}
	.n {
		margin-left: 6px;
		opacity: 0.7;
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
		width: 300px;
		padding: 4px;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--popover);
		color: var(--popover-foreground);
		box-shadow: 0 8px 28px rgb(0 0 0 / 0.22);
		font-size: 13px;
	}
	.menu .head {
		display: flex;
		justify-content: space-between;
		padding: 6px 8px;
		font-weight: 600;
	}
	.menu .head span,
	.menu .group,
	.menu .quiet,
	.menu small {
		color: var(--muted-foreground);
		font-weight: 400;
	}
	.menu .group {
		padding: 4px 8px 2px;
		font-size: 11.5px;
	}
	.menu .quiet {
		padding: 4px 8px 6px;
		font-size: 12px;
	}
	.menu button {
		display: flex;
		width: 100%;
		flex-wrap: wrap;
		justify-content: space-between;
		padding: 6px 8px;
		border-radius: 5px;
		text-align: left;
	}
	.menu button:hover,
	.menu button:focus-visible {
		background: var(--accent);
		outline: none;
	}
	.menu .row {
		display: flex;
		width: 100%;
		justify-content: space-between;
		gap: 8px;
	}
	.menu small {
		width: 100%;
		font-size: 11.5px;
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
		width: min(440px, calc(100vw - 32px));
		padding: 18px 18px 14px;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--popover);
		color: var(--popover-foreground);
	}
	.dialog h3 {
		margin: 0 0 8px;
		font-size: 15px;
		font-weight: 600;
	}
	.dialog p {
		margin: 0 0 14px;
		color: var(--muted-foreground);
		font-size: 13px;
		line-height: 1.5;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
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
