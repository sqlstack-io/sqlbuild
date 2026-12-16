<script lang="ts">
	import { latestAttempts } from './utils';
	import type { RowState } from './utils/run-tree';
	import { groupedCount, plural } from '$lib/format/plural';
	import type { RunDetailState } from './state.svelte';
	import { actionFilter, DONE_ACTIONS, QUICK, type QuickFilter } from './utils/log-query';
	import { JOB_OUTCOMES, memberOutcomes } from './utils/job-outcomes';

	// What the run did, on its own line under the title. A group shows its jobs, then its nodes, each a bar
	// of its states and beside it only what needs a look: failures, blocked jobs, warnings and what runs;
	// the bar and its title carry the rest, and a run with none of those names its outcome (12 succeeded).
	// A single job's run has room on one line for every state, its quick filters (skipped, built, waiting).
	// While the run goes, failed and running keep their slots at zero (faint), every number is as wide as
	// the total's, and jobs and nodes are two rows, so nothing moves. Each figure writes its words into the
	// log's filter and takes them out again; it reads as pressed whenever the filter holds them.
	let { view }: { view: RunDetailState } = $props();

	const s = $derived(view.summary);
	const members = $derived(view.detail?.children ?? []);
	/** Jobs, not attempts: a retried job counts once. */
	const jobTotal = $derived(latestAttempts(members).length);
	const live = $derived(view.active);
	const quiet = $derived(members.length > 0);
	const n = (x: number) => groupedCount(x);

	type Fig = { key: string; n: number; word: string; tone?: 'err' | 'warn' | 'run' | 'muted'; colour: string; note?: string; on: boolean; toggle: () => void; title: string };
	const COLOUR = { err: 'var(--sb-error)', run: 'var(--sb-running)', ok: 'var(--sb-success)', muted: 'var(--sb-text-faint)', warn: 'var(--sb-warning)', none: 'transparent' };

	const outcomes = $derived(memberOutcomes(members, view.queued));
	/** Ready jobs that retry a failed attempt, beside the ready count. */
	const readyRetries = $derived([...(view.queued?.values() ?? [])].filter((q) => !q.upstream && !q.notBefore && q.retry).length);
	const JOB_TITLES: Record<string, string> = {
		blocked: 'Show only the jobs held back by a node in another job, with no failure of their own',
		ready: 'Show only the jobs no upstream job holds back, next to start',
		'waiting on upstream': 'Show only the jobs waiting for the jobs they read from to finish',
		'waiting until a set time': 'Show only the jobs held on purpose until their not_before time'
	};
	/** Jobs holding a worker now, told on the running figure's hover; the location's worker limit isn't reported. */
	const workers = $derived(live ? latestAttempts(members).filter((r) => r.status === 'running' || r.status === 'launched' || r.status === 'unresponsive').length : null);
	const allJobFigs = $derived.by((): Fig[] => {
		const counts = new Map<string, number>();
		for (const o of outcomes.values()) counts.set(o, (counts.get(o) ?? 0) + 1);
		return JOB_OUTCOMES.map((o): Fig => {
			const on = view.jobFilter === o.text;
			return {
				key: o.text,
				n: counts.get(o.text) ?? 0,
				word: o.text,
				tone: o.tone,
				colour: o.text === 'failed' ? COLOUR.err : o.text === 'running' ? COLOUR.run : o.text === 'succeeded' ? COLOUR.ok : o.text === 'queued' || o.text === 'ready' || o.text === 'waiting on upstream' || o.text === 'waiting until a set time' ? COLOUR.none : COLOUR.muted,
				note: o.text === 'ready' && readyRetries ? `${readyRetries} retry` : undefined,
				on,
				toggle: () => (view.jobFilter = on ? null : o.text),
				title: `${on ? 'Show every job in the tree' : (JOB_TITLES[o.text] ?? `Show only the ${o.text} jobs in the tree`)}${o.text === 'running' && workers !== null ? `\nWorkers in use now: ${workers}` : ''}`
			};
		});
	});
	const jobFigs = $derived(pick(allJobFigs, ['failed', 'blocked', 'running', 'ready', 'waiting until a set time', 'waiting on upstream', 'skipped', 'cancelled'], 'succeeded'));

	/** The tree state each node figure narrows the run's tree to as well. */
	const TREE: Record<string, RowState> = { failed: 'failed', running: 'running', skipped: 'skipped', not_run: 'not_run', waiting: 'waiting', built: 'built' };
	const nodeFig = (key: string, count: number, word: string, filter: QuickFilter, tone: Fig['tone'], colour: string, note?: string): Fig => {
		const on = view.logHolds(filter.text);
		return {
			key,
			n: count,
			word,
			tone,
			colour,
			note,
			on,
			toggle: () => {
				view.toggleLog(filter.text);
				if (TREE[key]) view.treeFilter = on ? null : TREE[key];
			},
			title: on ? `Take ${filter.text} out of the log filter` : `Filter the log: ${filter.text}`
		};
	};
	/** A clone or janitor run says what it did to its nodes (copied, view recreated, archived…), never that it built them. */
	const acts = $derived(view.run?.work.command === 'clone' || view.run?.work.command === 'janitor');
	const doneFigs = $derived(
		acts
			? DONE_ACTIONS.filter((a) => s.actions.has(a)).map((a) => {
					const f = actionFilter(a);
					return nodeFig(`action:${a}`, s.actions.get(a)!, f.label, f, undefined, COLOUR.ok);
				})
			: [nodeFig('built', s.built, 'built', QUICK.built, undefined, COLOUR.ok, s.incremental ? `${s.incremental} incremental, +${n(s.incrementalRows)} rows` : undefined)]
	);
	const allNodeFigs = $derived([
			nodeFig('failed', s.failed, 'failed', QUICK.failed, 'err', COLOUR.err),
			nodeFig('checks_failed', s.checksFailed, s.checksFailed === 1 ? 'audit failed' : 'audits failed', QUICK.auditsFailed, 'err', COLOUR.none),
			// A clone's warnings (missing in origin, origin input older) have no done action, so they fill the bar themselves.
			nodeFig('warned', s.warned, s.warned === 1 ? 'warning' : 'warnings', QUICK.warnings, 'warn', acts ? COLOUR.warn : COLOUR.none),
			nodeFig('running', s.running, 'running', QUICK.running, 'run', COLOUR.run),
			nodeFig('skipped', s.skipped, 'skipped', QUICK.skipped, 'muted', COLOUR.muted),
			nodeFig('not_run', s.notRun, 'not run', QUICK.notRun, 'muted', COLOUR.muted),
			nodeFig('checks_not_run', s.checksNotRun, s.checksNotRun === 1 ? 'audit not run' : 'audits not run', QUICK.auditsNotRun, 'muted', COLOUR.none),
			nodeFig('waiting', s.waiting, 'waiting', QUICK.waiting, 'muted', COLOUR.none),
			...doneFigs
	]);
	const nodeFigs = $derived(pick(allNodeFigs, ['failed', 'checks_failed', 'warned', 'not_run', 'running'], doneFigs.map((f) => f.key)));

	function pick(figs: Fig[], loud: string[], done: string | string[]): Fig[] {
		// A pressed figure always stays, even at 0, so the filter it set can be taken off again.
		if (!quiet) return figs.filter((f) => f.n > 0 || f.on || (live && (f.key === 'failed' || f.key === 'running' || f.key === 'waiting')));
		const shown = figs.filter((f) => f.on || (loud.includes(f.key) && (f.n > 0 || (live && (f.key === 'failed' || f.key === 'running')))));
		const doneKeys = typeof done === 'string' ? [done] : done;
		return shown.some((f) => f.n > 0 || f.on) || live ? shown : figs.filter((f) => doneKeys.includes(f.key) && f.n > 0);
	}

	const nodeTotal = $derived(view.countedNodes.length);
	/** Slots are as wide as the larger total's figures, so the jobs' and the nodes' line up. */
	const widest = $derived(Math.max(jobTotal, nodeTotal));
	/** The bar's parts: every figure that fills it, in the figures' order, as shares of the total. */
	const segments = (figs: Fig[], total: number) => (total ? figs.filter((f) => f.n && f.colour !== 'transparent').map((f) => ({ key: f.key, share: f.n / total, colour: f.colour })) : []);
	/** The bar's title: every state with a count. */
	const barTitle = (figs: Fig[], total: number, unit: string) => `${plural(total, unit)}: ${figs.filter((f) => f.n).map((f) => `${n(f.n)} ${f.word}`).join(' · ')}`;
</script>

{#snippet line(unit: string, total: number, figs: Fig[], bar: Fig[], testid: string | undefined)}
	<span class="group-figs">
		<span class="unit">{plural(total, unit)}</span>
		<span class="bar" title={barTitle(bar, total, unit)} aria-hidden="true">
			{#each segments(bar, total) as seg (seg.key)}<i style:flex-grow={seg.share} style:background={seg.colour}></i>{/each}
		</span>
		<span class="slots">
		{#each figs as f (f.key)}
			<span class="part" style:min-width={live ? `${n(widest).length + f.word.length + 1}ch` : undefined}
				>{#if f.n || f.on}<a
						class="fig {f.tone ?? ''}"
						class:on={f.on}
						aria-current={f.on ? 'true' : undefined}
						data-testid={testid}
						href="?show={f.key}"
						onclick={(ev) => {
							ev.preventDefault();
							f.toggle();
						}}
						title={f.title}><span class="num">{n(f.n)}</span> {f.word}</a
					>{:else}<span class="fig zero"><span class="num">0</span> {f.word}</span>{/if}{#if f.note}<span class="faint">{` (${f.note})`}</span>{/if}</span
			>
		{/each}
		</span>
	</span>
{/snippet}

<div class="summary" class:rows={live && members.length > 0} data-testid="run-summary">
	{#if members.length}
		{@render line('job', jobTotal, jobFigs, allJobFigs, 'job-count')}
	{/if}
	{#if nodeTotal}
		{@render line('node', nodeTotal, nodeFigs, allNodeFigs, undefined)}
	{:else}
		<span class="faint">{live ? 'Starting…' : 'No nodes ran.'}</span>
	{/if}
</div>

<style>
	.summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 32px;
		font-size: 12.5px;
	}
	/* A group's jobs and nodes as two rows of one grid, units and bars aligned, so the header's height is the
	   same from the run's first second to its last. */
	.summary.rows {
		display: grid;
		grid-template-columns: auto auto 1fr;
		gap: 4px 12px;
	}
	.summary.rows .group-figs {
		display: contents;
	}
	.summary.rows .slots {
		display: inline-flex;
		gap: 4px 12px;
	}
	/* In a narrow window the figures wrap onto another line, each whole, rather than running off the page. */
	.slots {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 12px;
	}
	.group-figs {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 12px;
		white-space: nowrap;
	}
	/* On a phone the figures, and a figure's note, go under the bar when they don't fit beside it. */
	@media (max-width: 767px) {
		.group-figs,
		.slots {
			flex-wrap: wrap;
			row-gap: 4px;
			min-width: 0;
		}
		.part {
			white-space: normal;
		}
	}
	.unit {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	/* The run's states as one bar: what is still to come is the empty track. */
	.bar {
		display: inline-flex;
		width: 96px;
		height: 6px;
		overflow: hidden;
		border-radius: 999px;
		background: color-mix(in srgb, var(--foreground) 9%, transparent);
	}
	.bar i {
		flex-basis: 0;
		min-width: 2px;
		transition: flex-grow 0.4s ease;
	}
	@media (prefers-reduced-motion: reduce) {
		.bar i {
			transition: none;
		}
	}
	/*
	 * A figure is plain text in its meaning's colour, underlined on hover. While its filter is on it is a
	 * soft pill (tint fill, no border, fully round). The pill's room is always reserved: padding with an
	 * equal negative margin, so pressing it moves nothing.
	 */
	.fig {
		--tone: var(--foreground);
		margin: 0 -8px;
		padding: 2px 8px;
		border-radius: 999px;
		color: var(--foreground);
		cursor: pointer;
		line-height: 20px;
	}
	/* While the run goes, each slot holds room for its count at the total's width, so a count growing moves nothing after it. */
	.part {
		display: inline-block;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.fig:hover {
		text-decoration: underline;
	}
	.fig.on {
		background: color-mix(in srgb, var(--tone) 13%, transparent);
		text-decoration: none;
	}
	.fig.err {
		--tone: var(--sb-error);
		color: var(--sb-error);
	}
	.fig.warn {
		--tone: var(--sb-warning);
		color: var(--sb-warning);
	}
	.fig.muted {
		--tone: var(--sb-text-faint);
		color: var(--muted-foreground);
	}
	.fig.run {
		--tone: var(--sb-running);
		color: var(--sb-running);
	}
	.fig.zero {
		color: var(--sb-text-faint);
		cursor: default;
		opacity: 0.7;
	}
	.fig.zero:hover {
		text-decoration: none;
	}
	.faint {
		color: var(--sb-text-faint);
	}
</style>
