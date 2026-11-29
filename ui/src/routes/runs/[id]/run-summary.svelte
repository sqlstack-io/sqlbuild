<script lang="ts">
	import type { RowState } from './utils/run-tree';
	import { plural } from '$lib/format/plural';
	import type { RunDetailState } from './state.svelte';
	import { QUICK, type QuickFilter } from './utils/log-query';
	import { JOB_OUTCOMES } from './utils/job-outcomes';
	import { sessionOptions } from '$lib/session/options.svelte';

	// What the run did, in one line: problems first, then what it built. Each figure writes its words into
	// the log's filter (`outcome:built`, `kind:audit outcome:failed`…) and takes them out again; it reads as
	// pressed whenever the filter holds them, typed or clicked. A figure that is zero is left out.
	let { view }: { view: RunDetailState } = $props();

	const s = $derived(view.summary);
	/** A job group's members, counted by outcome. */
	const members = $derived(view.detail?.children ?? []);
	const jobFigs = $derived(JOB_OUTCOMES.map((o) => ({ ...o, n: members.filter((c) => o.of.includes(c.status)).length })).filter((o) => o.n));
	const rows = (n: number) => n.toLocaleString('en-GB');
	type Fig = { key: string; text: string; filter: QuickFilter; tone?: 'err' | 'warn' | 'run' | 'muted'; note?: string };
	/** On a group run, the tree state each figure narrows to. */
	const TREE: Record<string, RowState> = { failed: 'failed', running: 'running', skipped: 'skipped', not_run: 'skipped', waiting: 'waiting', succeeded: 'built' };
	const group = $derived(view.run?.kind === 'group');
	const figs = $derived.by((): Fig[] => {
		// Problems first, then what happened: "1 failed · 1 warning · 1 skipped · 7 built". Only failures
		// are red and warnings amber; skipped and not run are muted; built is plain text, never green.
		const out: (Fig | null)[] = [
			s.failed ? { key: 'failed', text: `${rows(s.failed)} failed`, filter: QUICK.failed, tone: 'err' } : null,
			s.checksFailed ? { key: 'checks_failed', text: `${plural(s.checksFailed, 'audit')} failed`, filter: QUICK.auditsFailed, tone: 'err' } : null,
			s.warned ? { key: 'warned', text: plural(s.warned, 'warning'), filter: QUICK.warnings, tone: 'warn' } : null,
			s.skipped ? { key: 'skipped', text: `${rows(s.skipped)} skipped`, filter: QUICK.skipped, tone: 'muted' } : null,
			s.notRun ? { key: 'not_run', text: `${rows(s.notRun)} not run`, filter: QUICK.notRun, tone: 'muted' } : null,
			s.checksNotRun ? { key: 'checks_not_run', text: `${plural(s.checksNotRun, 'audit')} not run`, filter: QUICK.auditsNotRun, tone: 'muted' } : null,
			s.running ? { key: 'running', text: `${rows(s.running)} running`, filter: QUICK.running, tone: 'run' } : null,
			s.waiting ? { key: 'waiting', text: `${rows(s.waiting)} waiting`, filter: QUICK.waiting, tone: 'muted' } : null,
			// The note sits only after its figure: no parenthesis without the count it explains.
			s.built ? { key: 'succeeded', text: `${rows(s.built)} built`, filter: QUICK.built, note: s.incremental ? `(${s.incremental} incremental, +${rows(s.incrementalRows)} rows)` : undefined } : null
		];

		return out.filter((f): f is Fig => !!f);
	});
</script>

<div class="summary" data-testid="run-summary">
	{#if members.length}
		<!-- Jobs and nodes each lead with their unit, so no count reads as the other's. -->
		<span class="unit">{plural(members.length, 'job')}:</span>
		{#each jobFigs as j, i (j.text)}{#if i}<span class="sep">{' · '}</span>{/if}{#if sessionOptions.on('job-count-filters')}<a
					class="fig {j.tone ?? ''}"
					class:on={view.jobFilter === j.text}
					aria-current={view.jobFilter === j.text ? 'true' : undefined}
					data-testid="job-count"
					href="?jobs={j.text}"
					onclick={(ev) => {
						ev.preventDefault();
						view.jobFilter = view.jobFilter === j.text ? null : j.text;
					}}
					title={view.jobFilter === j.text ? 'Show every job in the tree' : `Show only the ${j.text} jobs in the tree`}>{j.n} {j.text}</a
				>{:else}<span class="fig static {j.tone ?? ''}">{j.n} {j.text}</span>{/if}{/each}
		{#if figs.length}<span class="unit gap">{plural(view.nodes.length, 'node')}:</span>{/if}
	{/if}
	{#each figs as f, i (f.key)}
		<!-- Separators and spaces are real text, so the line reads the same copied or read aloud. -->
		{#if i}<span class="sep">{' · '}</span>{/if}
		<!-- A real link: the figure reads as text anywhere, and filters the timeline and log. -->
		<span class="part"
			><a
				class="fig {f.tone ?? ''}"
				class:on={view.logHolds(f.filter.text)}
				aria-current={view.logHolds(f.filter.text) ? 'true' : undefined}
				href="?show={f.key}"
				onclick={(ev) => {
					ev.preventDefault();
					const on = view.logHolds(f.filter.text);
					view.toggleLog(f.filter.text);
					if (group && TREE[f.key]) view.treeFilter = on ? null : TREE[f.key];
				}}
				title={view.logHolds(f.filter.text) ? `Take ${f.filter.text} out of the log filter` : `Filter the log: ${f.filter.text}`}>{f.text}</a
			>{#if f.note}<span class="faint">{` ${f.note}`}</span>{/if}</span
		>
	{:else}
		<span class="faint">{view.active ? 'Starting…' : 'No nodes ran.'}</span>
	{/each}
</div>

<style>
	.summary {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0;
		white-space: pre-wrap;
		font-size: 12.5px;
	}
	/*
	 * A figure is plain text in its meaning's colour, underlined on hover. While its filter is on it is a
	 * soft pill like the run's status pill (tint fill, no border, 24px tall, fully round). The pill's room
	 * is always reserved: padding with an equal negative margin, on an inline box whose vertical padding
	 * doesn't change the line, so pressing it moves nothing.
	 */
	.fig {
		--tone: var(--foreground);
		margin: 0 -8px;
		padding: 2px 8px;
		border-radius: 999px;
		color: var(--foreground);
		cursor: pointer;
		font-size: 12.5px;
		line-height: 20px;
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
	/* A job count is a fact, not a filter: no pill room, no hover. */
	.fig.static {
		margin: 0;
		padding: 0;
		cursor: default;
		text-decoration: none;
	}
	.unit {
		margin-right: 6px;
		color: var(--muted-foreground);
	}
	.gap {
		margin-left: 18px;
	}
	/* The separators keep clear of a pill's reserved room either side. */
	.sep {
		margin: 0 6px;
	}
	.sep,
	.faint {
		color: var(--sb-text-faint);
	}
</style>
