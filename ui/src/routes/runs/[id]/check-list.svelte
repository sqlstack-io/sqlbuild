<script lang="ts">
	import Button from '$lib/components/ui/button/button.svelte';
	import QueryPanel from './query-panel.svelte';
	import type { CheckEvidence, RunStatement } from '$lib/api';
	import { app } from '$lib/state/app.svelte';
	import type { CheckResult } from './utils/checks';
	import { groupedCount } from '$lib/format/plural';

	// A node's checks as a small table: problems first, each with its SQL as it ran and, for
	// a problem, the rows it found that the run kept. Used in a log line's details and in the drawer.
	let {
		checks,
		runId,
		statements = [],
		onstatement
	}: {
		checks: CheckResult[];
		runId: string;
		/** The run's statements, for a check's query ID and duration. */
		statements?: readonly RunStatement[];
		/** Shows the check's query in the Statements tab. */
		onstatement?: (statementId: string) => void;
	} = $props();

	const problems = $derived(checks.filter((c) => c.outcome !== 'passed'));
	const passed = $derived(checks.filter((c) => c.outcome === 'passed'));
	let all = $state(false);
	/** Problems, then a passing check or three; the rest behind "… N more passed". */
	const shown = $derived(all ? checks : [...problems, ...passed.slice(0, problems.length ? 1 : 3)]);
	const hidden = $derived(checks.length - shown.length);

	type Loaded<T> = { state: 'loading' } | { state: 'ok'; value: T } | { state: 'error'; message: string };
	let kept = $state<Record<string, Loaded<CheckEvidence>>>({});
	let openSql = $state<Set<string>>(new Set());
	let openRows = $state<Set<string>>(new Set());

	const toggled = (set: Set<string>, id: string) => {
		const next = new Set(set);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		return next;
	};
	function showSql(c: CheckResult) {
		openSql = toggled(openSql, c.id);
	}
	async function showRows(c: CheckResult) {
		openRows = toggled(openRows, c.id);
		const id = c.resultId;
		if (!id || !app.scope || kept[id]) return;
		kept = { ...kept, [id]: { state: 'loading' } };
		try {
			kept = { ...kept, [id]: { state: 'ok', value: await app.client.getRunCheckEvidence(app.scope, runId, id) } };
		} catch (e) {
			kept = { ...kept, [id]: { state: 'error', message: e instanceof Error ? e.message : String(e) } };
		}
	}
	/** A kept cell as text: null, a scalar, or a structured warehouse value as JSON. */
	const cell = (v: unknown) => (v == null ? 'null' : typeof v === 'object' ? JSON.stringify(v) : String(v));
	/** How many rows are shown of how many the check found, in the server's words for them. */
	const keptText = (shown: number, c: CheckResult) => {
		const all = `${groupedCount(c.count ?? shown)} ${c.noun ?? 'rows'}`;
		return c.count != null && shown < c.count ? `${groupedCount(shown)} of ${all}` : all;
	};
	const statementOf = (c: CheckResult) => statements.find((s) => s.id === c.statementId) ?? null;
	const GLYPH = { failed: '✗', warned: '⚠', passed: '✓', skipped: '–', 'not-run': '○' } as const;
	const SEVERITY = { failed: 'error', warned: 'warn', passed: '', skipped: '', 'not-run': '' } as const;
</script>

<div class="checks">
	{#each shown as c (c.id)}
		{@const st = statementOf(c)}
		<div class="check {c.outcome}">
			<span class="glyph">{GLYPH[c.outcome]}</span>
			<span class="name">{c.name}</span>
			<span class="what">{c.outcome === 'not-run' ? `not run${c.reason ? ` · ${c.reason}` : ''}` : c.outcome}{#if c.count != null}{` · ${groupedCount(c.count)} ${c.noun} (${SEVERITY[c.outcome]})`}{/if}</span>
			<span class="acts">
				{#if c.statementId}<Button variant="link" size="inline" class="text-[12px]" onclick={() => showSql(c)} aria-expanded={openSql.has(c.id)}>SQL {openSql.has(c.id) ? '▾' : '▸'}</Button>{/if}
				{#if c.keptRows && app.client.supports('getRunCheckEvidence')}<Button variant="link" size="inline" class="text-[12px]" onclick={() => showRows(c)} aria-expanded={openRows.has(c.id)}>rows {openRows.has(c.id) ? '▾' : '▸'}</Button>{/if}
			</span>
		</div>
		{#if openSql.has(c.id) && st}
			<!-- The check's query, in place: as it ran, with its query ID and duration. -->
			<div class="panel q"><QueryPanel statement={st} onstatements={onstatement ? () => onstatement(c.statementId!) : undefined} /></div>
		{/if}
		{#if openRows.has(c.id) && c.resultId}
			{@const got = kept[c.resultId]}
			<div class="panel" data-testid="check-rows">
				{#if got?.state === 'ok' && got.value.rows.length}
					<!-- raw-table: the rows a check found, whose columns come from the check -->
					<table>
						<thead><tr>{#each got.value.columns as col (col)}<th>{col}</th>{/each}</tr></thead>
						<tbody>
							{#each got.value.rows as row, i (i)}<tr>{#each row as v, j (j)}<td class:null={v == null}>{cell(v)}</td>{/each}</tr>{/each}
						</tbody>
					</table>
					<p class="faint">{keptText(got.value.rows.length, c)}</p>
				{:else if got?.state === 'ok'}<p class="faint">The run kept none of these rows.</p>
				{:else if got?.state === 'error'}<p class="faint">Couldn't load the rows: {got.message}</p>
				{:else}<p class="faint">Loading…</p>{/if}
			</div>
		{/if}
	{/each}
	{#if hidden > 0 || all}
		<Button variant="link" size="inline" class="more text-[12px]" onclick={() => (all = !all)}>{all ? 'Show fewer' : `… ${hidden} more passed`}</Button>
	{/if}
</div>

<style>
	.checks {
		display: flex;
		max-width: 780px;
		min-width: 0;
		flex-direction: column;
		gap: 2px;
		font-size: 12px;
	}
	.name,
	.what {
		overflow-wrap: anywhere;
	}
	.panel {
		min-width: 0;
		overflow-x: auto;
	}
	.check {
		display: grid;
		grid-template-columns: 16px minmax(0, 220px) minmax(0, 1fr) auto;
		align-items: baseline;
		gap: 10px;
	}
	.glyph {
		font-weight: 600;
	}
	.check.failed .glyph,
	.check.failed .what {
		color: var(--sb-error);
	}
	.check.warned .glyph,
	.check.warned .what {
		color: var(--sb-warning);
	}
	.check.passed .glyph {
		color: var(--sb-success);
	}
	.check.passed .what {
		color: var(--sb-text-faint);
	}
	.name {
		font-family: var(--font-mono);
	}
	.acts {
		display: inline-flex;
		gap: 12px;
	}
	.panel.q {
		padding: 0;
		border-left: 0;
	}
	.panel {
		margin: 2px 0 6px 26px;
		padding: 6px 10px;
		border-left: 2px solid var(--border-subtle);
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 14px;
		color: var(--sb-text-faint);
	}
	td,
	th {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	/* Inside the log's table too: these beat its cell styles. */
	.checks table {
		width: auto;
		border-collapse: collapse;
	}
	.checks th,
	.checks td {
		padding: 1px 16px 1px 0;
		border: 0;
		background: transparent;
		height: auto;
	}
	.checks th {
		color: var(--sb-text-faint);
		font-weight: 500;
		text-align: left;
	}
	.checks td.null {
		color: var(--sb-text-faint);
		font-style: italic;
	}
	.faint {
		margin: 4px 0 0;
		color: var(--sb-text-faint);
	}
	.checks :global(.more) {
		align-self: flex-start;
		margin: 2px 0 0 26px;
	}
</style>
