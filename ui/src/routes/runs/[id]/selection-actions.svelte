<script lang="ts">
	import { DEMO } from '$lib/api';
	import Button from '$lib/components/ui/button/button.svelte';
	import ConfirmDialog from '$lib/components/platform/confirm-dialog.svelte';
	import { groupedCount } from '$lib/format/plural';
	import { nodeLabel } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import type { createRunDetailState } from './state.svelte';
	import { downstreamInRun } from './utils/selection-rerun';

	// The selection bar's actions: rerun the selected nodes with what depends on them, or alone, as a new run of this
	// run's job or group linked as its rerun; and the selection on the plan page. Actions that can't apply say why.
	let { view }: { view: ReturnType<typeof createRunDetailState> } = $props();

	const selected = $derived(view.selected);
	/** The run's nodes downstream of the selection, unselected; null while the run's lineage isn't known. */
	const downstream = $derived.by(() => {
		if (!view.edgesKnown) return null;
		const chosen = new Set(selected);
		return downstreamInRun(selected, view.edges, new Set(view.countedNodes.map((n) => n.nodeKey))).filter((k) => !chosen.has(k));
	});
	const nodes = (n: number) => `${groupedCount(n)} ${n === 1 ? 'node' : 'nodes'}`;
	const why = $derived(
		!selected.length ? 'Select nodes first' : view.active ? 'Rerun once this run has ended' : !app.can('run.rerun') ? "You don't have permission to rerun this (run.rerun)" : null
	);
	let asking = $state<'downstream' | 'these' | null>(null);
	const owner = $derived(view.run?.jobKey ? `${view.run.kind === 'job_group' ? 'group' : 'job'} ${view.run.jobKey}` : 'an ad-hoc build');
	const listed = $derived.by(() => {
		const names = selected.map(nodeLabel);
		return names.length > 4 ? `${names.slice(0, 4).join(', ')} and ${groupedCount(names.length - 4)} more` : names.join(', ');
	});
	const body = $derived(
		asking === 'downstream'
			? `Starts a new run of ${owner} with ${listed}${downstream === null ? ' and what depends on them in this run' : downstream.length ? ` and the ${nodes(downstream.length)} in this run that depend on them` : ''}. It is listed as a rerun of this run, which keeps its outcome.`
			: `Starts a new run of ${owner} with ${listed} only. It is listed as a rerun of this run, which keeps its outcome.`
	);
</script>

{#if !DEMO}
	<span class="flex flex-none items-center gap-1.5" title={why ?? undefined} data-testid="selection-actions">
		<Button size="sm" disabled={!!why} onclick={() => (asking = 'downstream')} data-testid="rerun-selection-downstream">
			Rerun + downstream {#if selected.length}<span class="tabular-nums opacity-75">· {downstream === null ? `${groupedCount(selected.length)}+` : groupedCount(selected.length + downstream.length)}</span>{/if}
		</Button>
		<Button size="sm" variant="outline" disabled={!!why} onclick={() => (asking = 'these')} data-testid="rerun-selection">
			Just these {#if selected.length}<span class="tabular-nums opacity-75">· {groupedCount(selected.length)}</span>{/if}
		</Button>
	</span>
{/if}
{#if view.planLink && selected.length}
	<a class="flex-none px-1.5 text-[12.5px] text-[var(--sb-text-faint)] hover:text-foreground hover:underline" href={to(view.planLink)} data-testid="plan-these">Open in Plan…</a>
{/if}

<ConfirmDialog
	open={asking !== null}
	title={asking === 'downstream' ? `Rerun ${nodes(selected.length + (downstream?.length ?? 0))}?` : `Rerun ${nodes(selected.length)}?`}
	{body}
	confirm="Rerun"
	onconfirm={() => view.rerunSelection(asking === 'downstream')}
	onclose={() => (asking = null)}
/>
