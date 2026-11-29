<script lang="ts">
	import Modal from '$lib/components/platform/modal.svelte';
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import type { Run, RunEdge, RunNode, SnapshotChange } from '$lib/api';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import { exampleSnapshot, resumePlan, snapName, snapshotChoices, type ResumePreview } from './resume-preview.svelte';

	// PROTOTYPE: the Resume dialog. What to try again (the scope) and on which snapshot, with what each
	// choice touches, before anything runs.
	let {
		preview,
		groupKey,
		startedOn,
		members,
		nodes,
		edges,
		snapshots
	}: {
		preview: ResumePreview;
		groupKey: string;
		startedOn: string;
		members: Run[];
		nodes: RunNode[];
		edges: RunEdge[];
		snapshots: SnapshotChange[];
	} = $props();

	const plans = $derived(resumePlan(members, nodes, edges, preview.scope));
	const needed = $derived(new Set(nodes.filter((n) => plans.some((p) => p.runId === n.runId)).map((n) => n.nodeKey)));
	/** With nothing published since the group started, the preview offers the fix as an example. */
	const offered = $derived.by(() => {
		const base = snapshots.find((c) => c.snapshotId === startedOn);
		return base && !snapshots.some((c) => c.generation > base.generation) ? [exampleSnapshot(base), ...snapshots] : snapshots;
	});
	const all = $derived(snapshotChoices(offered, startedOn, needed));
	/** Newer snapshots and the group's own; older ones are counted, not listed. */
	const choices = $derived(all.filter((c) => c.started || c.snap.generation > (all.find((x) => x.started)?.snap.generation ?? Infinity)));
	const started = $derived(choices.find((c) => c.started)?.snap ?? null);
	// The newest usable snapshot is the default; the group's own is always usable.
	const picked = $derived(choices.find((c) => c.snap.snapshotId === preview.choice && !c.disabled) ?? choices.find((c) => !c.disabled) ?? null);
	/** The same plan for the other scope, so each option says what it covers. */
	const nodePlan = $derived(resumePlan(members, nodes, edges, 'nodes'));
	const jobPlan = $derived(resumePlan(members, nodes, edges, 'job'));
	const total = (ps: { onNew: number }[]) => ps.reduce((s, p) => s + p.onNew, 0);
	const failedJobs = $derived(jobPlan.filter((p) => p.failed));
	const toBuild = $derived(total(plans));
	const who = (s: SnapshotChange) => s.gitAuthor ?? s.publishedBy?.displayName ?? null;
	const list = (ps: { jobKey: string }[]) => (ps.length <= 2 ? ps.map((p) => p.jobKey).join(' and ') : `${ps[0].jobKey}, ${ps[1].jobKey} and ${ps.length - 2} more`);

	function resume() {
		if (!picked) return;
		preview.applied = { snap: picked.snap, plans, at: Date.now(), scope: preview.scope };
		preview.open = false;
	}
</script>

<Modal open={preview.open} title="Rerun failed" onclose={() => (preview.open = false)} testid="resume-dialog">
	<div class="body">
		<SegmentedFilter
			bind:value={preview.scope}
			label="What to rerun"
			options={[
				{ value: 'nodes', label: 'Failed nodes', count: total(nodePlan), title: 'The failed nodes and the nodes that read from them' },
				{ value: 'job', label: 'Failed jobs', count: total(jobPlan), title: `Every node of ${list(failedJobs)}, and the nodes that read from them` }
			]}
		/>

		<div class="snaps" role="radiogroup" aria-label="Snapshot">
			{#each choices as c (c.snap.snapshotId)}
				<label class="snap" class:on={picked?.snap.snapshotId === c.snap.snapshotId} class:off={!!c.disabled} title={c.disabled ?? formatStamp(c.snap.publishedAt)}>
					<input type="radio" name="snap" value={c.snap.snapshotId} checked={picked?.snap.snapshotId === c.snap.snapshotId} disabled={!!c.disabled} onchange={() => (preview.choice = c.snap.snapshotId)} />
					<span class="gen">{snapName(c.snap)}</span>
					<span class="meta">{c.disabled ?? [formatAgo(c.snap.publishedAt, app.now), who(c.snap), c.snap.gitRevision?.slice(0, 7)].filter(Boolean).join(' · ')}</span>
					{#if c.started}<span class="tag">current</span>{:else if c.snap.snapshotId === 'example-next'}<span class="tag">example</span>{/if}
				</label>
			{/each}
		</div>

		{#if picked && !picked.started}
			<p class="summary" data-testid="resume-summary">{plans.length} job{plans.length === 1 ? '' : 's'} move to {snapName(picked.snap)}. The rest stays on {snapName(started)}.</p>
		{/if}
	</div>
	{#snippet footer()}
		<Button variant="ghost" size="sm" onclick={() => (preview.open = false)}>Cancel</Button>
		<Button variant="accent" size="sm" disabled={!picked} onclick={resume} title="Preview: nothing runs" data-testid="resume-confirm">Rerun {toBuild.toLocaleString('en')} nodes</Button>
	{/snippet}
</Modal>

<style>
	.body {
		display: grid;
		gap: 14px;
		font-size: 12.5px;
	}
	.snaps {
		display: grid;
		gap: 4px;
	}
	.snap {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 7px 10px;
		border-radius: 6px;
		box-shadow: 0 0 0 1px var(--border);
		cursor: pointer;
	}
	.snap.on {
		box-shadow: 0 0 0 1px var(--primary);
	}
	.snap.off {
		cursor: not-allowed;
		color: var(--sb-text-faint);
	}
	.gen {
		font-family: var(--font-mono);
		font-weight: 500;
	}
	.meta {
		min-width: 0;
		flex: 1;
		overflow: hidden;
		color: var(--muted-foreground);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.off .meta {
		color: var(--sb-text-faint);
	}
	.tag {
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.summary {
		margin: 0;
		color: var(--muted-foreground);
	}
</style>
