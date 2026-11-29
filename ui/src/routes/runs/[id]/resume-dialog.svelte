<script lang="ts">
	import Modal from '$lib/components/platform/modal.svelte';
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
	const older = $derived(all.length - choices.length);
	const started = $derived(choices.find((c) => c.started)?.snap ?? null);
	// The newest usable snapshot is the default; the group's own is always usable.
	const picked = $derived(choices.find((c) => c.snap.snapshotId === preview.choice && !c.disabled) ?? choices.find((c) => !c.disabled) ?? null);
	const failedNodes = $derived(nodes.filter((n) => n.status === 'failed').length);
	/** The same plan for the other scope, so each option says what it covers. */
	const nodePlan = $derived(resumePlan(members, nodes, edges, 'nodes'));
	const jobPlan = $derived(resumePlan(members, nodes, edges, 'job'));
	const total = (ps: { onNew: number }[]) => ps.reduce((s, p) => s + p.onNew, 0);
	const failedJobs = $derived(jobPlan.filter((p) => p.failed));
	const stay = $derived(members.length - plans.length);
	const toBuild = $derived(total(plans));
	const who = (s: SnapshotChange) => s.gitAuthor ?? s.publishedBy?.displayName ?? null;
	const list = (ps: { jobKey: string }[]) => (ps.length <= 2 ? ps.map((p) => p.jobKey).join(' and ') : `${ps[0].jobKey}, ${ps[1].jobKey} and ${ps.length - 2} more`);

	function resume() {
		if (!picked) return;
		preview.applied = { snap: picked.snap, plans, at: Date.now(), scope: preview.scope };
		preview.open = false;
	}
</script>

<Modal open={preview.open} title="Resume {groupKey}" description="Try again from the failures, on the snapshot you pick. Work that already built stays; jobs the failures didn't touch keep their snapshot." onclose={() => (preview.open = false)} testid="resume-dialog">
	<div class="body">
		<fieldset>
			<legend>Try again</legend>
			<label class="opt" class:on={preview.scope === 'nodes'}>
				<input type="radio" name="scope" value="nodes" bind:group={preview.scope} />
				<span><span class="t">From the failed nodes</span><small>The {failedNodes.toLocaleString('en')} failed node{failedNodes === 1 ? '' : 's'} and the {(total(nodePlan) - failedNodes).toLocaleString('en')} that read from them, in any job: {total(nodePlan).toLocaleString('en')} nodes.</small></span>
			</label>
			<label class="opt" class:on={preview.scope === 'job'}>
				<input type="radio" name="scope" value="job" bind:group={preview.scope} />
				<span><span class="t">Whole failed job</span><small>Every node of {list(failedJobs)}, and the nodes that read from them: {total(jobPlan).toLocaleString('en')} nodes.</small></span>
			</label>
		</fieldset>

		<fieldset>
			<legend>On snapshot</legend>
			<div class="snaps">
				{#each choices as c (c.snap.snapshotId)}
					<label class="snap" class:on={picked?.snap.snapshotId === c.snap.snapshotId} class:off={!!c.disabled} title={c.disabled ?? undefined}>
						<input type="radio" name="snap" value={c.snap.snapshotId} checked={picked?.snap.snapshotId === c.snap.snapshotId} disabled={!!c.disabled} onchange={() => (preview.choice = c.snap.snapshotId)} />
						<span class="sn">
							<span class="row1"><span class="gen">{snapName(c.snap)}</span>{#if c.started}<span class="tag">this run's</span>{:else if c.snap.snapshotId === 'example-next'}<span class="tag">example, not published</span>{/if}<span class="when" title={formatStamp(c.snap.publishedAt)}>published {formatAgo(c.snap.publishedAt, app.now)}</span></span>
							<small>
								{#if c.disabled}{c.disabled}{:else if c.started}The same as the group's own retries{:else}{[who(c.snap) && `by ${who(c.snap)}`, c.snap.gitRevision && c.snap.gitRevision.slice(0, 7), c.added.length && `adds ${c.added.length} node${c.added.length === 1 ? '' : 's'}`].filter(Boolean).join(' · ') || 'No commit recorded'}{/if}
							</small>
						</span>
					</label>
				{/each}
			</div>
			{#if older}<small>{older} older snapshot{older === 1 ? '' : 's'} can't be used: Resume moves forward only.</small>{/if}
		</fieldset>

		{#if picked}
			<div class="summary" data-testid="resume-summary">
				<p>Moves to <b>{snapName(picked.snap)}</b>: {toBuild.toLocaleString('en')} nodes in {plans.length} job{plans.length === 1 ? '' : 's'} ({list(plans)}).</p>
				{#if !picked.started}<p>Stays on <b>{snapName(started)}</b>: everything else, including {stay} job{stay === 1 ? '' : 's'} with nothing downstream of the failure.</p>{/if}
				{#if picked.added.length}<p>If the retried nodes read from new ones ({snapName(picked.snap)} adds {picked.added.slice(0, 2).map((k) => k.replace(/^[a-z_]+:/, '')).join(', ')}{picked.added.length > 2 ? ` and ${picked.added.length - 2} more` : ''}), Resume builds those too.</p>{/if}
			</div>
		{/if}
	</div>
	{#snippet footer()}
		<span class="note">Preview: nothing runs</span>
		<Button variant="ghost" size="sm" onclick={() => (preview.open = false)}>Cancel</Button>
		<Button variant="accent" size="sm" disabled={!picked} onclick={resume} data-testid="resume-confirm">Resume on {snapName(picked?.snap)}</Button>
	{/snippet}
</Modal>

<style>
	.body {
		display: grid;
		gap: 14px;
		font-size: 12.5px;
	}
	fieldset {
		display: grid;
		gap: 6px;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.opt,
	.snap {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 8px 10px;
		border-radius: 6px;
		box-shadow: 0 0 0 1px var(--border);
		cursor: pointer;
	}
	.opt.on,
	.snap.on {
		box-shadow: 0 0 0 1px var(--primary);
	}
	.snap.off {
		cursor: not-allowed;
		color: var(--sb-text-faint);
	}
	input {
		margin-top: 3px;
	}
	.t,
	.gen {
		font-weight: 500;
	}
	.gen {
		font-family: var(--font-mono);
	}
	small {
		display: block;
		margin-top: 2px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.off small {
		color: var(--sb-text-faint);
	}
	.snaps {
		display: grid;
		gap: 6px;
	}
	.row1 {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 8px;
	}
	.tag {
		padding: 0 6px;
		border-radius: 4px;
		box-shadow: 0 0 0 1px var(--border);
		color: var(--muted-foreground);
		font-size: 11px;
	}
	.when {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.summary {
		display: grid;
		gap: 4px;
		color: var(--muted-foreground);
	}
	.summary b {
		color: var(--foreground);
		font-family: var(--font-mono);
		font-weight: 500;
	}
	.note {
		margin-right: auto;
		color: var(--sb-text-faint);
		font-size: 12px;
	}
</style>
