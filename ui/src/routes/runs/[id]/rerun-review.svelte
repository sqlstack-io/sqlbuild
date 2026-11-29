<script lang="ts">
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import type { Run, RunEdge, RunNode, SnapshotChange } from '$lib/api';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { app } from '$lib/state/app.svelte';
	import ArrowRightIcon from '@lucide/svelte/icons/arrow-right';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import { exampleSnapshot, rerunKeys, resumePlan, snapName, snapshotChoices, type ResumePreview } from './resume-preview.svelte';

	// PROTOTYPE: Rerun failed as a review, like the plan page: the snapshot it starts from and the one it
	// moves to, then what reruns and what stays, before anything runs.
	let {
		preview,
		groupKey,
		runId,
		startedOn,
		members,
		nodes,
		edges,
		snapshots
	}: {
		preview: ResumePreview;
		groupKey: string;
		runId: string;
		startedOn: string;
		members: Run[];
		nodes: RunNode[];
		edges: RunEdge[];
		snapshots: SnapshotChange[];
	} = $props();

	/** With nothing published since the group started, the preview offers the fix as an example. */
	const offered = $derived.by(() => {
		const base = snapshots.find((c) => c.snapshotId === startedOn);
		return base && !snapshots.some((c) => c.generation > base.generation) ? [exampleSnapshot(base), ...snapshots] : snapshots;
	});
	const keys = $derived(rerunKeys(nodes, edges, preview.scope));
	const plans = $derived(resumePlan(members, nodes, edges, preview.scope));
	const all = $derived(snapshotChoices(offered, startedOn, keys.affected));
	const started = $derived(all.find((c) => c.started)?.snap ?? null);
	/** Newer snapshots, newest first, then the run's own. */
	const choices = $derived(all.filter((c) => c.started || (started && c.snap.generation > started.generation)));
	const picked = $derived(choices.find((c) => c.snap.snapshotId === preview.choice && !c.disabled) ?? choices.find((c) => !c.disabled) ?? null);
	const moving = $derived(!!picked && !picked.started);

	const jobOf = $derived(new Map(members.map((m) => [m.id, m.jobKey ?? shortRunId(m.id)])));
	const moved = $derived(new Set(plans.map((p) => p.runId)));
	const stays = $derived(members.filter((m) => !moved.has(m.id)));
	const nodeCount = (runId: string) => nodes.filter((n) => n.runId === runId).length;

	type Section = 'seeds' | 'downstream' | 'new' | 'stays';
	let section = $state<Section>('seeds');
	let filter = $state('');
	const seedNodes = $derived(nodes.filter((n) => keys.seeds.has(n.nodeKey)));
	const downNodes = $derived(nodes.filter((n) => keys.affected.has(n.nodeKey) && !keys.seeds.has(n.nodeKey)));
	const added = $derived(moving ? picked!.added : []);
	const sections = $derived(
		[
			{ id: 'seeds' as const, label: preview.scope === 'job' ? 'Failed jobs' : 'Failed', count: seedNodes.length },
			{ id: 'downstream' as const, label: 'Reads from them', count: downNodes.length },
			added.length ? { id: 'new' as const, label: `New in ${snapName(picked!.snap)}`, count: added.length } : null,
			{ id: 'stays' as const, label: moving ? `Stays on ${snapName(started)}` : 'Not rerun', count: stays.length, jobs: true }
		].filter((s) => !!s)
	);
	const shown = $derived(sections.find((s) => s.id === section) ?? sections[0]);
	const toBuild = $derived(keys.affected.size + added.length);

	const STATUS: Record<string, string> = { failed: 'failed', skipped: 'skipped', not_run: 'not run', cancelled: 'cancelled', pending: 'waiting', running: 'building', success: 'built', warn: 'built' };
	const LIMIT = 300;
	const match = (text: string) => !filter.trim() || text.toLowerCase().includes(filter.trim().toLowerCase());
	const rows = $derived.by(() => {
		if (shown.id === 'stays') return stays.filter((m) => match(m.jobKey ?? '')).map((m) => ({ key: m.id, name: m.jobKey ?? shortRunId(m.id), job: '', note: `${nodeCount(m.id).toLocaleString('en')} nodes`, state: m.status }));
		if (shown.id === 'new') return added.filter(match).map((k) => ({ key: k, name: nodeLabel(k), job: '', note: 'new', state: 'new' }));
		const list = shown.id === 'seeds' ? seedNodes : downNodes;
		return list.filter((n) => match(n.nodeKey)).map((n) => ({ key: n.nodeKey, name: nodeLabel(n.nodeKey), job: jobOf.get(n.runId) ?? '', note: STATUS[n.status] ?? n.status, state: n.status }));
	});
	const who = (s: SnapshotChange) => s.gitAuthor ?? s.publishedBy?.displayName ?? null;
	const facts = (s: SnapshotChange) => [formatAgo(s.publishedAt, app.now), who(s), s.gitRevision?.slice(0, 7)].filter(Boolean).join(' · ');

	function rerun() {
		if (!picked) return;
		preview.applied = { snap: picked.snap, plans, at: Date.now(), scope: preview.scope };
		preview.open = false;
	}
</script>

<div class="review" data-testid="rerun-review">
	<div class="top">
		<div class="title">
			<h2>Rerun failed</h2>
			<span class="faint">in {groupKey} · run <span class="mono">{shortRunId(runId)}</span></span>
			<Button variant="ghost" size="sm" class="ml-auto" onclick={() => (preview.open = false)} aria-label="Back to the run"><XIcon />Back to the run</Button>
		</div>

		<div class="snapshots">
			<div class="snap">
				<span class="lbl">Current snapshot</span>
				<span class="gen-row"><span class="gen">{snapName(started)}</span></span>
				{#if started}<span class="facts" title={formatStamp(started.publishedAt)}>{facts(started)}</span>{/if}
			</div>
			<ArrowRightIcon size={16} class="arrow" />
			<div class="snap" class:to={moving}>
				<span class="lbl">Rerun on</span>
				<span class="gen-row"><span class="gen">{snapName(picked?.snap)}</span>{#if picked?.started}<span class="faint">the same snapshot</span>{:else if picked?.snap.snapshotId === 'example-next'}<span class="faint">example, not published</span>{/if}</span>
				{#if picked}<span class="facts" title={formatStamp(picked.snap.publishedAt)}>{facts(picked.snap)}</span>{/if}
				{#if choices.length > 1}
					<SegmentedFilter value={picked?.snap.snapshotId ?? ''} label="Snapshot to rerun on" options={choices.map((c) => ({ value: c.snap.snapshotId, label: snapName(c.snap), disabled: !!c.disabled, title: c.disabled ?? undefined }))} onselect={(v) => (preview.choice = v)} />
				{/if}
			</div>
		</div>

		<div class="scope">
			<SegmentedFilter bind:value={preview.scope} label="What to rerun" options={[{ value: 'nodes', label: 'Failed nodes' }, { value: 'job', label: 'Failed jobs' }]} />
			<span class="faint">{preview.scope === 'job' ? 'Every node of the failed jobs, and what reads from them' : 'The failed nodes, and what reads from them'}</span>
		</div>
	</div>

	<div class="plan">
		<nav class="sections" aria-label="Sections">
			<div class="head"><span>Will rerun</span><b>{toBuild.toLocaleString('en')}</b></div>
			{#each sections as s (s.id)}
				{#if s.id === 'stays'}<div class="sep"></div>{/if}
				<!-- raw-button: a section of the review -->
				<button class:on={shown.id === s.id} onclick={() => ((section = s.id), (filter = ''))}><span>{s.label}</span><span class="n">{s.count.toLocaleString('en')}{'jobs' in s ? ' jobs' : ''}</span></button>
			{/each}
		</nav>
		<div class="list">
			<div class="list-head">
				<h3>{shown.label} <span class="faint">{shown.count.toLocaleString('en')}{shown.id === 'stays' ? ' jobs' : ' nodes'}</span></h3>
				<label class="search"><SearchIcon size={13} /><input placeholder="Filter" bind:value={filter} aria-label="Filter {shown.label}" /></label>
			</div>
			{#if rows.length}
				<ul>
					{#each rows.slice(0, LIMIT) as r (r.key)}
						<li><span class="nm">{r.name}</span><span class="job">{r.job}</span><span class="st s-{r.state}">{r.note}</span></li>
					{/each}
				</ul>
				{#if rows.length > LIMIT}<p class="faint more">and {(rows.length - LIMIT).toLocaleString('en')} more; filter to find one</p>{/if}
			{:else}
				<p class="faint more">{filter ? 'Nothing matches' : 'Nothing here'}</p>
			{/if}
		</div>
	</div>

	<div class="foot">
		<span class="faint">{moving ? `${plans.length} job${plans.length === 1 ? '' : 's'} move to ${snapName(picked?.snap)} · ${stays.length} stay on ${snapName(started)}` : `Reruns on ${snapName(started)}`}</span>
		<Button variant="ghost" size="sm" onclick={() => (preview.open = false)}>Cancel</Button>
		<Button variant="accent" size="sm" disabled={!picked} onclick={rerun} title="Preview: nothing runs" data-testid="resume-confirm"><RotateCcwIcon />Rerun {toBuild.toLocaleString('en')} nodes</Button>
	</div>
</div>

<style>
	.review {
		position: absolute;
		inset: 0;
		z-index: 30;
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--background);
		font-size: 12.5px;
	}
	.top {
		display: grid;
		gap: 14px;
		padding: 16px 24px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.title {
		display: flex;
		align-items: baseline;
		gap: 10px;
	}
	h2 {
		font-family: var(--font-display);
		font-size: 18px;
		font-weight: 600;
	}
	.mono,
	.gen,
	.nm {
		font-family: var(--font-mono);
	}
	.faint {
		color: var(--muted-foreground);
	}
	.snapshots {
		display: flex;
		align-items: stretch;
		gap: 12px;
	}
	.snapshots :global(.arrow) {
		align-self: center;
		flex: none;
		color: var(--muted-foreground);
	}
	.snap {
		display: grid;
		flex: 1;
		max-width: 420px;
		align-content: start;
		gap: 3px;
		padding: 10px 12px;
		border-radius: 6px;
		box-shadow: 0 0 0 1px var(--border);
	}
	.snap.to {
		box-shadow: 0 0 0 1px var(--primary);
	}
	.snap :global(.segmented-filter) {
		margin-top: 6px;
	}
	.lbl {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.gen-row {
		display: flex;
		align-items: baseline;
		gap: 8px;
	}
	.gen {
		font-size: 14px;
		font-weight: 500;
	}
	.facts {
		color: var(--muted-foreground);
	}
	.scope {
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.plan {
		display: flex;
		min-height: 0;
		flex: 1;
		gap: 32px;
		padding: 16px 24px;
	}
	.sections {
		display: grid;
		width: 300px;
		flex: none;
		align-content: start;
		gap: 2px;
	}
	.sections .head {
		display: flex;
		justify-content: space-between;
		padding: 4px 12px 8px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.sections .head b {
		color: var(--foreground);
		font-size: 14px;
		font-weight: 600;
	}
	.sections button {
		display: flex;
		justify-content: space-between;
		padding: 7px 12px;
		border-left: 2px solid transparent;
		border-radius: 2px;
		text-align: left;
	}
	.sections button:hover {
		background: var(--sb-hover);
	}
	.sections button.on {
		border-left-color: var(--primary);
		background: var(--sb-hover);
	}
	.sections .n {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.sep {
		height: 1px;
		margin: 6px 0;
		background: var(--border-subtle);
	}
	.list {
		display: flex;
		min-width: 0;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		gap: 10px;
	}
	.list-head {
		display: grid;
		gap: 8px;
	}
	h3 {
		font-size: 14px;
		font-weight: 500;
	}
	.search {
		display: flex;
		max-width: 440px;
		align-items: center;
		gap: 6px;
		padding: 5px 10px;
		border-radius: 4px;
		box-shadow: inset 0 0 0 1px var(--border);
		color: var(--muted-foreground);
	}
	.search input {
		flex: 1;
		border: 0;
		background: none;
		color: var(--foreground);
		outline: none;
	}
	ul {
		min-height: 0;
		margin: 0;
		padding: 0;
		overflow: auto;
		list-style: none;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 220px 80px;
		gap: 12px;
		padding: 6px 0;
		border-bottom: 1px solid var(--border-subtle);
	}
	.nm {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.job,
	.st {
		color: var(--muted-foreground);
	}
	.s-failed {
		color: var(--sb-error);
	}
	.s-new {
		color: var(--foreground);
	}
	.more {
		margin: 4px 0 0;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 10px;
		padding: 10px 24px;
		border-top: 1px solid var(--border-subtle);
		background: var(--sb-surface-low);
	}
	.foot .faint {
		margin-right: auto;
	}
</style>
