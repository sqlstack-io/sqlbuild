<script lang="ts">
	import type { ComponentProps } from 'svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import type { RunNode, RunStatement } from '$lib/api';
	import { plural } from '$lib/format/plural';
	import LogTab from '@sqlstack/dagnet-ui/run-pane/log-tab.svelte';
	import type { DownloadLine } from '@sqlstack/dagnet-ui/run-pane/log-tab';
	import CheckList from './check-list.svelte';
	import QueryPanel from './query-panel.svelte';
	import type { LogEntry } from './utils';
	import { LOG_TAB } from './utils/log-tab';

	// SQLBuild's Log tab (@sqlstack/dagnet-ui/run-pane/log-tab.svelte): around the run's events, a node's queries under its line,
	// a failed node's statement as it ran with its error, and a check row's checks.
	type Shared = ComponentProps<typeof LogTab<RunNode, LogEntry>>;
	let {
		parts,
		grouped,
		runId,
		printed = $bindable(false),
		memberOf,
		memory,
		statements = [],
		onquery,
		onframe,
		onnode,
		onopenfailure,
		onshownfailures,
		attemptOf,
		earlier,
		nodeNames,
		runTerms,
		tagsOf,
		query = $bindable('')
	}: Pick<Shared, 'parts' | 'grouped' | 'runId' | 'printed' | 'memberOf' | 'memory' | 'onframe' | 'onnode' | 'onopenfailure' | 'onshownfailures' | 'attemptOf' | 'earlier' | 'nodeNames' | 'runTerms' | 'tagsOf' | 'query'> & {
		/** The run's statements, for a node's queries and a check's query ID and duration. */
		statements?: readonly RunStatement[];
		/** Shows a query in the Statements tab. */
		onquery?: (statementId: string, nodeKey: string) => void;
	} = $props();

	// Nodes whose queries are listed under their outcome row; Back to the page restores them.
	// svelte-ignore state_referenced_locally
	let expanded = $state<Set<string>>(new Set((memory?.logQueries as string[] | undefined) ?? []));
	$effect(() => {
		if (memory) memory.logQueries = [...expanded];
	});
	function toggle(id: string) {
		const next = new Set(expanded);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		expanded = next;
	}

	/** The run's statements by ID and, for build statements (not checks'), by run and node: read once per statements read. */
	const statementIndex = $derived.by(() => {
		const byId = new Map<string, RunStatement>();
		const byNode = new Map<string, RunStatement[]>();
		for (const q of statements) {
			byId.set(q.id, q);
			if (q.kind === 'audit') continue;
			const key = `${q.runId}|${q.nodeKey}`;
			(byNode.get(key) ?? byNode.set(key, []).get(key)!).push(q);
		}
		return { byId, byNode };
	});
	/** A node line's queries (its build statements, not its checks'), or a query row's own statement. */
	function queriesOf(e: LogEntry): RunStatement[] {
		if (e.statementId && e.category === 'queries') {
			const q = statementIndex.byId.get(e.statementId);
			return q ? [q] : [];
		}
		return e.node ? (statementIndex.byNode.get(`${e.runId}|${e.node.nodeKey}`) ?? []) : [];
	}
	/** A query in one line, for the filter's text search and the download: `completed · model · 300 rows`, its warehouse ID and error. */
	const queryText = (q: RunStatement) => [`Query ${q.status}`, q.kind, q.rowsAffected == null ? null : `${q.rowsAffected} rows`, q.queryId, q.error].filter(Boolean).join(' · ');

	// A typed word searches a node's queries too.
	const searchText = (e: LogEntry) => queriesOf(e).map(queryText);
	// A node line's queries follow it in the download, indented.
	const extraLines = (e: LogEntry, line: DownloadLine) => (e.node ? queriesOf(e) : []).map((q) => line(q.startedAt, q.runId, q.status === 'failed' ? 'error' : 'info', q.nodeKey, `  ${queryText(q)}`));
	const ownFailure = (e: LogEntry) => e.node?.status === 'failed' && queriesOf(e).some((q) => q.status === 'failed');
	const opened = (e: LogEntry) => expanded.has(e.id) && queriesOf(e).length > 0;
</script>

<LogTab host={LOG_TAB} {parts} {grouped} {runId} bind:printed {memberOf} {memory} {onframe} {onnode} {onopenfailure} {onshownfailures} {attemptOf} {earlier} {nodeNames} {runTerms} {tagsOf} bind:query searchKey={statementIndex} {searchText} {extraLines} {ownFailure} {opened}>
	{#snippet actions(e: LogEntry)}
		{#if queriesOf(e).length}
			<!-- The node's queries open in place, under its line; only "In Statements" changes tab. -->
			<DisclosureButton
				open={expanded.has(e.id)}
				onclick={(ev: MouseEvent) => {
					ev.stopPropagation();
					toggle(e.id);
				}}
				class="gap-0.5 text-[11.5px]">{plural(queriesOf(e).length, 'query', 'queries')}</DisclosureButton
			>
		{/if}
		{#if e.statementId && e.category === 'queries' && queriesOf(e).length}
			<Button
				variant="link"
				size="inline"
				class="font-mono text-[11px]"
				onclick={(ev: MouseEvent) => {
					ev.stopPropagation();
					toggle(e.id);
				}}
				title="Show this query here">SQL {expanded.has(e.id) ? '▾' : '▸'}</Button
			>
		{/if}
	{/snippet}
	{#snippet detail(e: LogEntry)}
		{#if e.checks?.length}
			<div class="checks-wrap"><CheckList checks={e.checks} runId={e.runId} {statements} onstatement={onquery && e.nodeKey ? (id) => onquery(id, e.nodeKey!) : undefined} /></div>
		{/if}
	{/snippet}
	{#snippet failure(e: LogEntry)}
		<!-- A SQL failure in place: the statement as it ran and its error. -->
		{#each queriesOf(e).filter((q) => q.status === 'failed') as q (q.id)}
			<div class="inline-wrap"><QueryPanel statement={q} onstatements={onquery ? () => onquery(q.id, q.nodeKey) : undefined} /></div>
		{/each}
	{/snippet}
	{#snippet below(e: LogEntry)}
		{#each queriesOf(e) as q (q.id)}
			<div class="inline-wrap"><QueryPanel statement={q} onstatements={onquery ? () => onquery(q.id, q.nodeKey) : undefined} /></div>
		{/each}
	{/snippet}
</LogTab>

<style>
	.inline-wrap {
		margin: 8px 0 2px;
		max-width: 980px;
	}
	.checks-wrap {
		margin: 8px 0 0;
		padding: 8px 12px;
		border-left: 2px solid var(--border-subtle);
	}
</style>
