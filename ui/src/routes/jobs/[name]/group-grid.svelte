<script lang="ts">
	// A job group's last runs as a grid, as Airflow and Databricks show a DAG's
	// history. Rows are member jobs, opening to their nodes; columns are the group's last 14 runs, oldest on
	// the left; each cell is a status square with its duration in the tooltip. Sort by the order the group
	// declares, by failing most, or by the slowest trend (how much longer each run took than the one before).
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import Loading from '$lib/components/loading.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import type { Run, RunNode } from '$lib/api';
	import { untrack } from 'svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { to } from '$lib/paths';
	import { nodeLabel, nodeStatusTone } from '$lib/operate/labels';
	import { runStatusLabel, runStatusTone } from '$lib/status';

	let { group, members }: { group: string; members: string[] } = $props();
	const RUNS = 14;

	/** The group's last 14 runs, oldest first, each with its member runs by job. */
	const history = createResource(async (client, scope) => {
		const runs = (await client.listRuns(scope, { jobKey: group, limit: 50 })).filter((r) => !r.parentRunId).slice(0, RUNS).reverse();
		const children = await Promise.all(runs.map((r) => client.listRuns(scope, { parentRunId: r.id })));
		return runs.map((run, i) => ({ run, members: new Map(children[i].map((c) => [c.jobKey ?? c.id, c])) }));
	}, ['runs']);
	const cols = $derived(history.data ?? []);

	const dur = (r: Run | undefined) => (r?.startedAt ? (r.endedAt ? Date.parse(r.endedAt) : app.now) - Date.parse(r.startedAt) : null);
	const span = (ms: number | null) => (ms == null ? '–' : ms < 60_000 ? `${Math.round(ms / 1000)}s` : ms < 3_600_000 ? `${Math.floor(ms / 60_000)}m ${String(Math.round((ms % 60_000) / 1000)).padStart(2, '0')}s` : `${Math.floor(ms / 3_600_000)}h ${String(Math.floor((ms % 3_600_000) / 60_000)).padStart(2, '0')}m`);
	/** A column's label: its day, or its time when the runs shown share one day, so each column reads apart. */
	const oneDay = $derived(new Set(cols.map((c) => new Date(c.run.queuedAt).toDateString())).size <= 1);
	const day = (iso: string) => (oneDay ? new Date(iso).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' }) : new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' }));
	const failed = (r: Run | undefined) => !!r && (r.status === 'failed' || r.status === 'presumed_failed');

	/** How much longer each run takes than the one before, as a share of the average: least squares over the finished runs. */
	function trend(values: (number | null)[]): number {
		const pts = values.map((v, i) => [i, v] as const).filter((p): p is readonly [number, number] => p[1] != null);
		if (pts.length < 3) return 0;
		const mx = pts.reduce((a, p) => a + p[0], 0) / pts.length;
		const my = pts.reduce((a, p) => a + p[1], 0) / pts.length;
		const slope = pts.reduce((a, p) => a + (p[0] - mx) * (p[1] - my), 0) / Math.max(1e-9, pts.reduce((a, p) => a + (p[0] - mx) ** 2, 0));
		return my ? slope / my : 0;
	}
	type Row = { key: string; runs: (Run | undefined)[]; failures: number; trend: number; last: number | null };
	const rows = $derived(
		members.map((key): Row => {
			const runs = cols.map((c) => c.members.get(key));
			const finished = runs.map((r) => (r?.endedAt ? dur(r) : null));
			return { key, runs, failures: runs.filter(failed).length, trend: trend(finished), last: finished.filter((v) => v != null).at(-1) ?? null };
		})
	);
	let sort = $state<'order' | 'failing' | 'trend'>('order');
	const sorted = $derived(sort === 'failing' ? [...rows].sort((a, b) => b.failures - a.failures || b.trend - a.trend) : sort === 'trend' ? [...rows].sort((a, b) => b.trend - a.trend) : rows);
	const trendText = (t: number) => (Math.abs(t) < 0.01 ? 'steady' : `${t > 0 ? '+' : '−'}${Math.round(Math.abs(t) * 100)}% a run`);

	// ---- a member opened to its nodes: each of its runs' detail, read once per run and status ----
	let open = $state<Set<string>>(new Set());
	/** Nodes by member run and the status they were read at, so the columns can move on and a run that ends is read again. */
	let nodeRuns = $state<Record<string, RunNode[] | null>>({});
	/** Why a member's runs couldn't be read, by member job. */
	let readError = $state<Record<string, string>>({});
	let showAllNodes = $state<Set<string>>(new Set());
	const readKey = (r: Run) => `${r.id}:${r.status}`;
	const unread = (row: Row) => row.runs.filter((r): r is Run => !!r && !(readKey(r) in nodeRuns));
	function toggle(row: Row) {
		const next = new Set(open);
		if (!next.delete(row.key)) next.add(row.key);
		open = next;
	}
	/** Runs being read now, so a reload of the columns doesn't read them twice. */
	const reading = new Set<string>();
	// An open member reads the runs its columns show and it has not read yet; Try again clears its error and reads again.
	$effect(() => {
		const scope = app.scope;
		if (!scope) return;
		for (const row of rows) {
			if (!open.has(row.key) || readError[row.key]) continue;
			const missing = untrack(() => unread(row)).filter((r) => !reading.has(readKey(r)));
			if (!missing.length) continue;
			for (const r of missing) reading.add(readKey(r));
			Promise.all(missing.map(async (r) => [readKey(r), (await app.client.getRunDetail(scope, r.id))?.nodes ?? null] as const))
				.then(
					(read) => (nodeRuns = { ...nodeRuns, ...Object.fromEntries(read) }),
					(e) => (readError = { ...readError, [row.key]: e instanceof Error ? e.message : String(e) })
				)
				.finally(() => missing.forEach((r) => reading.delete(readKey(r))));
		}
	});
	function retry(member: string) {
		const { [member]: _, ...rest } = readError;
		readError = rest;
	}
	type NodeRow = { key: string; cells: (RunNode | undefined)[]; failures: number; trend: number };
	function nodeRows(row: Row): NodeRow[] {
		const per = row.runs.map((r) => (r ? (nodeRuns[readKey(r)] ?? null) : null));
		const byKey = new Map<string, (RunNode | undefined)[]>();
		per.forEach((nodes, i) => {
			for (const n of nodes ?? []) (byKey.get(n.nodeKey) ?? byKey.set(n.nodeKey, Array(per.length).fill(undefined)).get(n.nodeKey)!)[i] = n;
		});
		const ms = (n: RunNode | undefined) => (n?.startedAt && n.endedAt ? Date.parse(n.endedAt) - Date.parse(n.startedAt) : null);
		const out = [...byKey].map(([key, cells]) => ({ key, cells, failures: cells.filter((c) => c?.status === 'failed').length, trend: trend(cells.map(ms)) }));
		return sort === 'trend' ? out.sort((a, b) => b.trend - a.trend) : out.sort((a, b) => b.failures - a.failures || b.trend - a.trend);
	}
	const NODES_SHOWN = 25;
</script>

<div class="grid-view" data-testid="group-grid">
	<div class="head">
		<SegmentedFilter label="Sort" bind:value={sort} options={[{ value: 'order', label: 'Group order' }, { value: 'failing', label: 'Failing most' }, { value: 'trend', label: 'Slowest trend' }]} />
		<span class="faint">{members.length} jobs · last {cols.length} runs, oldest on the left</span>
	</div>
	{#if !history.data}
		<div class="pad"><Loading lines={6} /></div>
	{:else}
		<div class="scroll sb-scroll">
			<table style:--cols={cols.length}>
				<thead>
					<tr>
						<th class="name">Job</th>
						{#each cols as c (c.run.id)}
							<th class="cell-h" title="{runStatusLabel[c.run.status]} · {span(dur(c.run))}"><a href={to(`/runs/${c.run.id}`)}><i style:background={runStatusTone[c.run.status]}></i>{day(c.run.queuedAt)}</a></th>
						{/each}
						<th class="num">Failed</th>
						<th class="num">Last</th>
						<th class="num">Trend</th>
					</tr>
				</thead>
				<tbody>
					{#each sorted as row (row.key)}
						{@const o = open.has(row.key)}
						<tr class="member">
							<td class="name"><button onclick={() => toggle(row)} aria-expanded={o}><span class="chev" class:o><ChevronRightIcon size={13} /></span><span class="mono">{row.key}</span></button></td>
							{#each row.runs as r, i (i)}
								<td class="sq-cell">{#if r}<a class="sq" href={to(`/runs/${r.id}`)} style:background={runStatusTone[r.status]} title="{row.key} · {day(cols[i].run.queuedAt)} · {runStatusLabel[r.status]} · {span(dur(r))}{r.nodeCounts.failed ? ` · ${r.nodeCounts.failed} nodes failed` : ''}" aria-label="{row.key} on {day(cols[i].run.queuedAt)}: {runStatusLabel[r.status]}"></a>{:else}<span class="sq none" title="Not in this run"></span>{/if}</td>
							{/each}
							<td class="num" class:bad={row.failures}>{row.failures ? `${row.failures} of ${cols.length}` : '–'}</td>
							<td class="num">{span(row.last)}</td>
							<td class="num" class:slower={row.trend > 0.03}>{trendText(row.trend)}</td>
						</tr>
						{#if o}
							{#if readError[row.key]}
								<tr class="nodes"><td class="sub note error" colspan={cols.length + 4}><span role="alert">Couldn't read the runs of {row.key}: {readError[row.key]}</span> <Button variant="link" size="inline" onclick={() => retry(row.key)}>Try again</Button></td></tr>
							{:else if unread(row).length}
								<tr class="nodes"><td class="sub note faint" colspan={cols.length + 4}>Reading {row.runs.filter(Boolean).length} runs of {row.key}…</td></tr>
							{:else}
								{@const nrows = nodeRows(row)}
								{@const shown = showAllNodes.has(row.key) ? nrows : nrows.slice(0, NODES_SHOWN)}
								{#each shown as n (n.key)}
									<tr class="nodes">
										<td class="name sub mono" title={n.key}>{nodeLabel(n.key)}</td>
										{#each n.cells as c, i (i)}
											<td class="sq-cell">{#if c}<span class="sq small" style:background={nodeStatusTone[c.status]} title="{n.key} · {day(cols[i].run.queuedAt)} · {c.status}{c.startedAt && c.endedAt ? ` · ${span(Date.parse(c.endedAt) - Date.parse(c.startedAt))}` : ''}"></span>{:else}<span class="sq small none"></span>{/if}</td>
										{/each}
										<td class="num" class:bad={n.failures}>{n.failures ? `${n.failures} of ${cols.length}` : '–'}</td>
										<td class="num"></td>
										<td class="num" class:slower={n.trend > 0.03}>{trendText(n.trend)}</td>
									</tr>
								{/each}
								{#if nrows.length > NODES_SHOWN}
									<tr class="nodes"><td class="name sub" colspan={cols.length + 4}><button class="more" onclick={() => (showAllNodes = new Set([...showAllNodes, row.key]))}>{showAllNodes.has(row.key) ? '' : `Show all ${nrows.length.toLocaleString('en')} nodes, failing and slowing first`}</button></td></tr>
								{/if}
							{/if}
						{/if}
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>

<style>
	.note.error {
		color: var(--sb-error);
	}
	/* A message across a member's row: it wraps, and nothing in it is cut off or covered. */
	.note {
		white-space: normal;
	}
	.grid-view {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 24px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.pad {
		padding: 24px;
	}
	.scroll {
		min-height: 0;
		flex: 1;
		overflow: auto;
		padding: 0 24px 24px;
	}
	table {
		border-collapse: collapse;
		font-size: 12.5px;
		font-variant-numeric: tabular-nums;
	}
	th {
		position: sticky;
		top: 0;
		z-index: 1;
		padding: 8px 6px;
		background: var(--background);
		color: var(--sb-text-faint);
		font-size: 11px;
		font-weight: 500;
		text-align: left;
		white-space: nowrap;
	}
	.cell-h {
		width: 34px;
		text-align: center;
	}
	.cell-h a {
		display: inline-flex;
		flex-direction: column;
		align-items: center;
		gap: 3px;
		color: var(--sb-text-faint);
	}
	.cell-h a:hover {
		color: var(--foreground);
	}
	.cell-h i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
	}
	td {
		padding: 2px 6px;
		white-space: nowrap;
	}
	.name {
		min-width: 260px;
		max-width: 340px;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--foreground);
	}
	.member td {
		border-top: 1px solid var(--border-subtle);
		padding-block: 5px;
	}
	.sub {
		padding-left: 28px;
		color: var(--muted-foreground);
	}
	.mono {
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
	}
	.member .mono {
		font-weight: 500;
	}
	.chev {
		display: inline-flex;
		color: var(--sb-text-faint);
		transition: transform 0.12s;
	}
	.chev.o {
		transform: rotate(90deg);
	}
	.sq-cell {
		text-align: center;
	}
	.sq {
		display: inline-block;
		width: 18px;
		height: 18px;
		border-radius: 2px;
		vertical-align: middle;
	}
	a.sq:hover {
		outline: 2px solid var(--foreground);
		outline-offset: 1px;
	}
	.sq.small {
		width: 12px;
		height: 12px;
		opacity: 0.85;
	}
	.sq.none {
		background: transparent;
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.num {
		padding-left: 14px;
		color: var(--muted-foreground);
		text-align: right;
	}
	.bad {
		color: var(--sb-error);
	}
	.slower {
		color: var(--sb-warning);
	}
	.faint {
		color: var(--sb-text-faint);
		font-size: 12px;
	}
	.more {
		color: var(--primary);
		font-size: 12px;
	}
</style>
