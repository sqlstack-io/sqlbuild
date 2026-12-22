<script lang="ts">
	import { untrack } from 'svelte';
	import { countBy } from '@sqlstack/ui-kit/list/count-by';
	import { groupedCount, plural } from '$lib/format/plural';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import MiddleTruncate from '@sqlstack/ui-kit/list/middle-truncate.svelte';
	import { sameList } from '@sqlstack/ui-kit/list/middle-truncate';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { to } from '$lib/paths';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import type { RunEventLevel, RunNode, RunStatement } from '$lib/api';
	import CheckList from './check-list.svelte';
	import QueryPanel from './query-panel.svelte';
	import TracebackPanel from '$lib/shared/run-drawers/traceback-panel.svelte';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import type { LogEntry } from './utils';
	import type { Attempt } from './types';
	import { countsOf, inTimeOrder, perPart } from './utils/events';
	import { describeQuery, holdsText, isError, kindOf, outcomeOf, OUTCOMES, QUICK, QUICK_LIST, toggleText, type QuickFilter } from './utils/log-query';
	import { CHECK_FAILED_CODE, fullStamp, soFarText, tracebackOf } from './utils';
	import { app } from '$lib/state/app.svelte';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import * as DropdownMenu from '@sqlstack/ui-kit/dropdown-menu';
	import LogFilter, { type FilterOption } from '$lib/shared/run-log/log-filter.svelte';
	import type { MenuGroup } from '$lib/shared/suggest-menu.svelte';
	import { suggestTerms, type RunTerm, type TermKind } from './utils/run-terms';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import ActiveFilter from '$lib/shared/run-log/active-filter.svelte';
	import { cn } from '@sqlstack/ui-kit/utils';
	import { buttonVariants } from '@sqlstack/ui-kit/button/button.svelte';

	let {
		parts,
		grouped,
		runId,
		printed = $bindable(false),
		memberOf = () => null,
		memory,
		statements = [],
		onquery,
		onframe,
		onnode,
		onstatement,
		onopenfailure,
		onshownfailures,
		attemptOf = () => null,
		earlier = () => [],
		nodeNames = new Set(),
		runTerms = [],
		tagsOf = () => [],
		query = $bindable('')
	}: {
		/**
		 * The log's one filter: the text in its box. The page's quick filters (header figures, Pick chips)
		 * and this tab's Errors chip, Levels and Kinds only write words into it.
		 */
		query?: string;
		/** The log in one part per run, each in time order; a part's array is kept while its run is unchanged. */
		parts: LogEntry[][];
		grouped: boolean;
		runId: string;
		/** Whether what the run printed is shown; a failing run's last printed block always is. */
		printed?: boolean;
		/** A node name clicked: the log shows only that node. */
		onnode?: (nodeKey: string) => void;
		/** The page's memory, so Back restores the log as it was. */
		memory?: Record<string, unknown>;
		/** A frame in a node's own code: show that line in the drawer. */
		onframe?: (nodeKey: string, line: number) => void;
		/** The run's statements, for a check's query ID and duration. */
		statements?: readonly RunStatement[];
		/** Shows a check's query in the Statements tab. */
		onquery?: (statementId: string, nodeKey: string) => void;
		/** A group run's member job, by member run, for its Job column. */
		memberOf?: (runId: string) => string | null;
		/** Opens a query's statement, with its SQL. */
		onstatement?: (nodeKey: string) => void;
		/** A failed node's row opened: its error is read, if it hasn't been. */
		onopenfailure?: (node: RunNode) => void;
		/** The failed nodes of the rows drawn, whenever they change: their errors are read, if they haven't been. */
		onshownfailures?: (nodes: RunNode[]) => void;
		/** A retried job's attempt at a member run: which it is, of how many, when it started and on which version. */
		attemptOf?: (runId: string) => Attempt | null;
		/** A failed node's earlier attempts in its job, oldest first. */
		earlier?: (node: RunNode) => RunNode[];
		/** The run's node names, lower case: `node:` with one of them is that node alone, logged yet or not. */
		nodeNames?: ReadonlySet<string>;
		/** The run's jobs, nodes, tags and states with their counts, which a bare word in the filter offers. */
		runTerms?: readonly RunTerm[];
		/** A node's tags, for `tag:`. */
		tagsOf?: (nodeKey: string) => readonly string[];
	} = $props();

	// The levels, each its own button: one level at a time, pressed again for every level. Errors and
	// warnings carry their counts; debug shows only when the run logged some.
	const LEVELS: { value: RunEventLevel; quick: QuickFilter; label: string }[] = [
		{ value: 'error', quick: QUICK.errors, label: 'Errors' },
		{ value: 'warn', quick: QUICK.warnings, label: 'Warnings' },
		{ value: 'info', quick: QUICK.info, label: 'Info' },
		{ value: 'debug', quick: QUICK.debug, label: 'Debug' }
	];
	// One source of truth: the filter text. The level buttons and the Kinds menu only write
	// `level:` and `kind:` into it.
	// Back to the page restores the log as it was: its filter, stream and open rows.
	const mem = <T>(key: string, fallback: T): T => (memory && key in memory ? (memory[key] as T) : fallback);
	// Long printed blocks fold to their first lines.
	const FOLD = 4;
	// svelte-ignore state_referenced_locally
	let open = $state<Set<string>>(new Set(mem<string[]>('logFolded', [])));
	// Nodes whose queries are listed under their outcome row.
	// svelte-ignore state_referenced_locally
	let expanded = $state<Set<string>>(new Set(mem<string[]>('logQueries', [])));

	// Events | Output: the run's events, or what sqb and the nodes printed (`printed`).
	// What the tab reads from each part (its rows in the stream shown, the values the filter suggests, the
	// level counts) is kept with the part, so a live update reads again only the runs it moved.
	const hasOutput = $derived(parts.some((p) => countsOf(p).output > 0));
	const entryCount = $derived(parts.reduce((sum, p) => sum + p.length, 0));
	const jobOf = (e: LogEntry) => e.jobKey ?? memberOf(e.runId);
	const inMode = (e: LogEntry) => (printed ? e.category === 'output' : e.category !== 'output');
	type Facets = { rows: LogEntry[]; kinds: Set<string>; outcomes: Set<string>; levels: Set<string>; levelCounts: Map<string, number>; nodes: Set<string>; jobs: Set<string>; streams: Set<string> };
	const facetsOf = perPart((part): Facets => {
		const rows = part.filter(inMode);
		const f: Facets = { rows, kinds: new Set(), outcomes: new Set(), levels: new Set(), levelCounts: new Map(), nodes: new Set(), jobs: new Set(), streams: new Set() };
		for (const e of part) {
			if (e.nodeKey) f.nodes.add(nodeLabel(e.nodeKey));
			const job = jobOf(e);
			if (job) f.jobs.add(job);
			if (e.stream) f.streams.add(e.stream);
		}
		for (const e of rows) {
			f.kinds.add(kindOf(e));
			const outcome = outcomeOf(e);
			if (outcome) f.outcomes.add(outcome);
			f.levels.add(e.level);
			// Errors and warnings in what the switch shows, as the Errors filter counts them.
			if (e.level !== 'error' || isError(e)) f.levelCounts.set(e.level, (f.levelCounts.get(e.level) ?? 0) + 1);
		}
		return f;
	});
	const facets = $derived.by(() => {
		const key = printed;
		return parts.map((p) => facetsOf(p, key));
	});
	const modeCount = $derived(facets.reduce((sum, f) => sum + f.rows.length, 0));
	const valuesOf = (pick: (f: Facets) => Set<string>) => [...new Set(facets.flatMap((f) => [...pick(f)]))].sort();
	const sumCounts = (maps: Map<string, number>[]) => {
		const sum = new Map<string, number>();
		for (const m of maps) for (const [k, n] of m) sum.set(k, (sum.get(k) ?? 0) + n);
		return sum;
	};
	// svelte-ignore state_referenced_locally
	let stream = $state<'all' | 'stdout' | 'stderr'>(mem('logStream', 'all'));
	// `kind:` is what a row is (node, audit, query, run, log…); `outcome:` how it ended (built, failed…).
	type Term = { key: string; value: string };
	const terms = $derived(
		query
			.trim()
			.split(/\s+/)
			.filter(Boolean)
			.map((t): Term => {
				const m = t.match(/^(node|kind|outcome|level|job|stream|tag):(.*)$/i);
				return m ? { key: m[1].toLowerCase(), value: m[2].toLowerCase() } : { key: 'text', value: t.toLowerCase() };
			})
	);
	const runTags = $derived(new Set(runTerms.filter((t) => t.kind === 'tag').map((t) => t.value.toLowerCase())));
	const holds = (e: LogEntry, t: Term) => {
		if (!t.value) return true;
		// A whole node name, as a node's link writes it, is that node; part of a name is every node holding it, as Find reads it.
		if (t.key === 'node') return !!e.nodeKey && (nodeNames.has(t.value) ? nodeLabel(e.nodeKey).toLowerCase() === t.value : nodeLabel(e.nodeKey).toLowerCase().includes(t.value));
		// A whole tag of the run is that tag, as its suggestion counts it; part of one is every tag holding it.
		if (t.key === 'tag') return !!e.nodeKey && tagsOf(e.nodeKey).some((tag) => (runTags.has(t.value) ? tag.toLowerCase() === t.value : tag.toLowerCase().includes(t.value)));
		if (t.key === 'kind') return t.value.split(',').includes(kindOf(e));
		// `outcome:failed,cancelled` is any of them.
		if (t.key === 'outcome') return t.value.split(',').includes(outcomeOf(e) ?? '');
		if (t.key === 'level') return t.value === 'error' ? isError(e) : e.level === (t.value === 'warning' ? 'warn' : t.value);
		if (t.key === 'job') return jobOf(e)?.toLowerCase() === t.value;
		if (t.key === 'stream') return e.stream === t.value;
		return [e.nodeKey ?? '', e.text, e.title, ...queriesOf(e).map(queryText)].join(' ').toLowerCase().includes(t.value);
	};
	const matchesExcept = (e: LogEntry, skip: string | null) => terms.every((t) => t.key === skip || holds(e, t)) && (!printed || stream === 'all' || e.stream === stream);
	const termValue = (key: string) => terms.find((t) => t.key === key && t.value)?.value ?? null;
	const kind = $derived(termValue('kind') ?? 'all');
	/** The one "Showing …" line, read from the text alone: typed or clicked, the same words read the same. */
	const showing = $derived(describeQuery(query, QUICK_LIST));
	/** Writes `key:value` into the filter text, in place of any earlier one; null takes it out. */
	function setTerm(key: string, value: string | null) {
		const kept = query.split(/\s+/).filter((t) => t && !t.toLowerCase().startsWith(`${key}:`));
		query = [...kept, ...(value ? [`${key}:${value}`] : [])].join(' ') + (kept.length || value ? ' ' : '');
	}
	const kindValues = $derived(printed ? [] : valuesOf((f) => f.kinds));
	const filterOptions = $derived.by((): FilterOption[] => {
		const outcomes = new Set(valuesOf((f) => f.outcomes));
		return [
			{ prefix: 'node', hint: 'a node', values: valuesOf((f) => f.nodes) },
			{ prefix: 'kind', hint: 'node, audit, query, run, log', values: kindValues },
			{ prefix: 'outcome', hint: 'built, failed, skipped, not-run, passed…; a,b for either', values: OUTCOMES.filter((o) => outcomes.has(o)) },
			{ prefix: 'level', hint: 'error, warn, info', values: valuesOf((f) => f.levels) },
			{ prefix: 'job', hint: 'a member job', values: grouped ? valuesOf((f) => f.jobs) : [] },
			{ prefix: 'stream', hint: 'stdout or stderr', values: printed ? valuesOf((f) => f.streams) : [] },
			{ prefix: 'tag', hint: "a node's tag", values: runTerms.filter((t) => t.kind === 'tag').map((t) => t.value) }
		];
	});
	/** A bare word's suggestions from the run, written in the filter's words: a state is what its header figure writes, so it shows only its nodes. */
	const STATE_TEXT: Record<string, string> = { failed: QUICK.failed.text, built: QUICK.built.text, skipped: QUICK.skipped.text, 'not run': QUICK.notRun.text, running: QUICK.running.text, waiting: QUICK.waiting.text };
	const KEY_OF: Partial<Record<TermKind, string>> = { job: 'job', node: 'node', tag: 'tag' };
	function bare(word: string): MenuGroup[] {
		const outcomes = new Set(valuesOf((f) => f.outcomes));
		const kinds: TermKind[] = [...(grouped ? (['job'] as const) : []), 'node', 'tag', ...(printed ? [] : (['state'] as const))];
		return suggestTerms(runTerms, word, kinds).map((g) => ({
			name: g.name,
			items: g.items.flatMap((t) => {
				if (t.kind !== 'state') return [{ text: `${KEY_OF[t.kind]}:${t.value}`, count: t.count }];
				const text = STATE_TEXT[t.value];
				return text.replace(/^.*outcome:/, '').split(',').some((o) => outcomes.has(o)) ? [{ text, count: t.count }] : [];
			})
		})).filter((g) => g.items.length);
	}
	// A count shows only when it matters: errors and warnings in what the switch shows, none when zero.
	// Counted over the whole stream, not what the filter leaves: the chips and their counts never come and go as it changes.
	const streamLevels = $derived(sumCounts(facets.map((f) => f.levelCounts)));
	const levelButtons = $derived(LEVELS.filter((l) => l.value !== 'debug' || streamLevels.get('debug')).map((l) => ({ ...l, count: streamLevels.get(l.value) ?? 0, on: holdsText(query, l.quick.text) })));
	// Rows whose structured details are open in place; long text stays folded until "show more".
	// svelte-ignore state_referenced_locally
	let detailOpen = $state<Set<string>>(new Set(mem<string[]>('logDetails', [])));
	// svelte-ignore state_referenced_locally
	let longOpen = $state<Set<string>>(new Set(mem<string[]>('logLong', [])));
	$effect(() => {
		if (memory) Object.assign(memory, { logStream: stream, logFolded: [...open], logQueries: [...expanded], logDetails: [...detailOpen], logLong: [...longOpen] });
	});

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
	/** Each part's rows the filter leaves, and its counts for each Kinds choice (what the rest of the filter leaves). */
	const filteredOf = perPart((part) => {
		const rows = facetsOf(part, printed).rows;
		return { shown: rows.filter((e) => matchesExcept(e, null)), kinds: countBy(rows.filter((e) => matchesExcept(e, 'kind')), (e): string => kindOf(e)) };
	});
	/** What the filtered rows depend on besides the part: a new one whenever any of it changes. */
	// The statements matter only to a typed word, which searches a node's queries too.
	const filterKey = $derived({ terms, printed, stream, statements: terms.some((t) => t.key === 'text') ? statementIndex : null });
	const filtered = $derived.by(() => {
		const key = filterKey;
		return parts.map((p) => filteredOf(p, key));
	});
	const shown = $derived(inTimeOrder(filtered.map((f) => f.shown)));
	const kindCounts = $derived(sumCounts(filtered.map((f) => f.kinds)));
	const kindOptions = $derived([{ value: 'all', label: 'All kinds', count: [...kindCounts.values()].reduce((a, b) => a + b, 0) }, ...kindValues.map((k) => ({ value: k, label: k, count: kindCounts.get(k) ?? 0 }))]);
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

	function toggle<T>(set: Set<T>, value: T): Set<T> {
		const next = new Set(set);
		if (next.has(value)) next.delete(value);
		else next.add(value);
		return next;
	}

	function download() {
		const line = (at: string, run: string, level: string, nodeKey: string | null, text: string) => [at, grouped ? run : null, level, nodeKey ?? '', text].filter((v) => v !== null).join('\t');
		// A node line's queries follow it, indented.
		const queries = (e: LogEntry) => (e.node ? queriesOf(e) : []).map((q) => line(q.startedAt, q.runId, q.status === 'failed' ? 'error' : 'info', q.nodeKey, `  ${queryText(q)}`));
		const text = shown.flatMap((e) => [line(e.at, e.runId, e.level, e.nodeKey, e.since ? `${e.text} · ${soFarText(e.since, app.now)}` : e.text), ...queries(e)]).join('\n');
		const url = URL.createObjectURL(new Blob([text + '\n'], { type: 'text/plain' }));
		const a = document.createElement('a');
		a.href = url;
		const node = termValue('node');
		a.download = `${runId}${node ? `-${node}` : ''}.log`;
		a.click();
		URL.revokeObjectURL(url);
	}
	// The rows drawn: their failed nodes' errors and warned nodes' warnings are read as they come into view, and never twice.
	let drawn = $state({ first: 0, last: 0 });
	$effect(() => {
		if (!onshownfailures) return;
		const read: RunNode[] = [];
		// A row left open on an earlier visit lists its earlier attempts' errors too.
		for (const e of shown.slice(drawn.first, drawn.last)) {
			if (e.node?.status === 'failed') read.push(e.node, ...(detailOpen.has(e.id) ? earlier(e.node) : []));
			else if (e.node?.warningCount) read.push(e.node);
		}
		if (read.length) untrack(() => onshownfailures(read));
	});
	// The names the Node column fits: each part's longest few, read again only for the parts a live update moved,
	// and the same list while they are the same, so the columns stay as they are.
	const longestOf = new WeakMap<Set<string>, string[]>();
	function longest(names: Set<string>): string[] {
		let kept = longestOf.get(names);
		if (kept) return kept;
		let most = 0;
		for (const t of names) if (t.length > most) most = t.length;
		kept = [];
		for (const t of names) if (t.length >= most - 4 && kept.length < 20) kept.push(t);
		longestOf.set(names, kept);
		return kept;
	}
	let nodeFit: string[] = [];
	let jobFit: string[] = [];
	const nodeFitNames = $derived((nodeFit = sameList(nodeFit, [...new Set(facets.flatMap((f) => longest(f.nodes)))])));
	// Job names are few, and not monospaced: the column fits them all, not only the longest.
	const jobNames = $derived((jobFit = sameList(jobFit, grouped ? valuesOf((f) => f.jobs) : [])));
	const logColumns = $derived<TableColumn[]>([
		// Full timestamps, never cropped.
		{ id: 'time', label: 'Time', width: '206px' },
		// Names fit the column up to a cap, cut in the middle past it; the reader can drag either column wider.
		{ id: 'node', label: 'Node', resize: { key: 'sqlbuild.log.node', fit: nodeFitNames, min: 120, cap: 420, max: 900 } },
		// A group run's member job, its own column: a link to that job's run.
		...(grouped ? [{ id: 'job', label: 'Job', resize: { key: 'sqlbuild.log.job', fit: jobNames, min: 100, cap: 280, max: 600 } }] : []),
		...(printed ? [] : [{ id: 'tag', label: '', width: '78px' }]),
		{ id: 'what', label: printed ? 'Message' : 'Event', minWidth: 300, truncate: false }
	]);
	// The table's header pins right under this toolbar as the log scrolls.
	let headHeight = $state(0);
</script>

<!-- Controls right after what they act on, from the left: what to show, then narrow it. -->
<div class="log-head" bind:clientHeight={headHeight}>
<div class="filters">
	{#if hasOutput}
		<SegmentedFilter
			label="Show"
			value={printed ? 'output' : 'events'}
			onselect={(v: string) => (printed = v === 'output')}
			options={[
				{ value: 'events', label: 'Events' },
				{ value: 'output', label: 'Output' }
			]}
		/>
	{/if}
	{#if printed}
		<SegmentedFilter
			label="Stream"
			bind:value={stream}
			options={[
				{ value: 'all', label: 'All' },
				{ value: 'stdout', label: 'stdout' },
				{ value: 'stderr', label: 'stderr' }
			]}
		/>
	{/if}
	<LogFilter bind:value={query} options={filterOptions} {bare} />
	<!-- Each level its own button, writing `level:` into the filter or taking it out. Pressed is a background
	     only, and errors and warnings always show their count, so the toolbar never moves. -->
	<div class="levels" role="group" aria-label="Levels">
		{#each levelButtons as l (l.value)}
			{@const tone = l.value === 'error' && l.count ? 'err' : l.value === 'warn' && l.count ? 'warn' : ''}
			<Button variant="ghost" size="sm" class={['count', tone, l.on && 'on sb-pressed']} aria-pressed={l.on} disabled={(l.value === 'error' || l.value === 'warn') && !l.count && !l.on} onclick={() => (query = toggleText(query, l.quick.text))} title={l.on ? `Take ${l.quick.text} out of the filter` : `Filter the log: ${l.quick.text}`}>{l.value === 'error' || l.value === 'warn' ? `${l.label} ${l.count}` : l.label}</Button>
		{/each}
	</div>
	{#if !printed && kindValues.length > 1}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger class={cn(buttonVariants({ variant: 'ghost', size: 'sm' }), 'menu-trigger')} aria-label="Kinds">{kind === 'all' ? 'Kinds' : kind} <ChevronDownIcon size={13} /></DropdownMenu.Trigger>
			<DropdownMenu.Content class="w-44">
				<DropdownMenu.RadioGroup value={kind} onValueChange={(v) => setTerm('kind', v === 'all' ? null : v)}>
					{#each kindOptions as k (k.value)}<DropdownMenu.RadioItem value={k.value}>{k.label}<span class="menu-count">{k.count}</span></DropdownMenu.RadioItem>{/each}
				</DropdownMenu.RadioGroup>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
	<span class="grow"></span>
	<Button variant="ghost" size="sm" onclick={download} disabled={!shown.length} title="Download the rows shown as a text file"><DownloadIcon />Download</Button>
</div>

<!-- The Showing line's own slot, there whether or not a filter is on, so nothing above or below it moves. -->
<div class="filter-slot">
	{#if showing}
		<ActiveFilter what={showing.label} typed={showing.typed} shown={shown.length} total={modeCount} noun="event" onclear={() => (query = '')} testid="log-filter-active" />
	{/if}
</div>
</div>

<DataTable class="static compact log" embedded pinned={headHeight} columns={logColumns} rows={shown} key={(e) => e.id} onwindow={(r) => {
		if (r.first !== drawn.first || r.last !== drawn.last) drawn = r;
	}} empty={entryCount ? 'Nothing in the log matches these filters.' : 'Nothing logged yet.'}>
	{#snippet row(e)}
			<tr class:error={e.level === 'error'} class:warn={e.level === 'warn'} class:stderr={e.stream === 'stderr'}>
				<td class="faint nowrap mono stamp" title={formatStamp(e.at)}>{fullStamp(e.at)}</td>
				<td class="mono" class:faint={!e.nodeKey} title={e.nodeKey ? `Show only ${e.nodeKey} in the log` : undefined}>
					<!-- A real link: it filters the log to the node, and reads as the node's name anywhere. -->
					{#if e.nodeKey && onnode}<a
							class="node-link"
							href="?node={encodeURIComponent(e.nodeKey)}"
							aria-label={nodeLabel(e.nodeKey)}
							onclick={(ev) => {
								ev.preventDefault();
								onnode(e.nodeKey!);
							}}><MiddleTruncate text={nodeLabel(e.nodeKey)} title={null} /></a
						>{:else if e.nodeKey}<MiddleTruncate text={nodeLabel(e.nodeKey)} title={null} />{:else}—{/if}
				</td>
				{#if grouped}
					<td class="jobcell">{#if memberOf(e.runId)}<a class="member" href={to(`/runs/${e.runId}`)} aria-label={memberOf(e.runId)} title="{memberOf(e.runId)}: open its run {shortRunId(e.runId)}"><MiddleTruncate text={memberOf(e.runId)!} title={null} /></a>{:else if e.jobKey}<span class="member"><MiddleTruncate text={e.jobKey} /></span>{/if}</td>
				{/if}
				{#if !printed}<td class="tagcell">{#if e.tag && !e.tag.repeats}<span class="tag" style:--tone={e.tag.tone}>{e.tag.text}</span>{/if}</td>{/if}
				<td class:out={e.stream} class:opens={!!e.details?.length} onclick={() => {
						if (!e.details?.length) return;
						detailOpen = toggle(detailOpen, e.id);
						if (detailOpen.has(e.id) && e.node?.status === 'failed') onopenfailure?.(e.node);
					}}>
					{#if e.omitted && e.nodeKey}
						<!-- The live view is capped: earlier lines are in the paged viewer, not here. -->
						{#if app.client.supports('getNodeOutputIndex')}<a class="omitted" href={to(`/runs/${e.runId}/output/${e.nodeKey}`)}>+{groupedCount(e.omitted)} lines · open in viewer →</a>{:else}<span class="omitted">+{groupedCount(e.omitted)} lines</span>{/if}
					{:else if e.stream}
						{@const lines = e.text.split('\n')}
						<span title={e.title}>{open.has(e.id) || lines.length <= FOLD ? e.text : lines.slice(0, FOLD).join('\n')}</span>
						{#if lines.length > FOLD}<Button variant="link" size="inline" class="mt-0.5 flex font-sans text-[11.5px]" onclick={() => (open = toggle(open, e.id))}>{open.has(e.id) ? 'Show less' : `Show all ${lines.length} lines`}</Button>{/if}
					{:else}
						<!-- What happened, wrapping on the left; its caret and query buttons beside its first line. -->
						<div class="what">
							{#if e.category === 'nodes' && e.id.startsWith('node-')}
								<!-- A node's outcome line: its glyph in its colour, then what it did. -->
								{@const said = e.since ? `${e.text} · ${soFarText(e.since, app.now)}` : e.text}
								<!-- A failed node's code is a tag beside its message, which reads on from it. -->
								{@const code = e.code ? `[${e.code}]` : ''}
								{@const at = code ? said.indexOf(code) : -1}
								<span class="said" class:whole={!e.details?.length} title={said}><b class="glyph" style:color={e.tone}>{said.slice(0, 1)}</b>{#if at > 0}{said.slice(1, at)}<span class="code" data-testid="error-code">{e.code}</span>{said.slice(at + code.length)}{:else}{said.slice(1)}{/if}</span>
								{#if e.node?.status === 'failed'}{@const a = attemptOf(e.runId)}{#if a}<span class="attempt" data-testid="row-attempt">attempt {a.k}/{a.n}{#if a.next?.queued}<span class="next">{` → retry queued${a.next.position !== null ? ` #${a.next.position}` : ''}`}</span>{:else if a.next}<span class="next">{' → '}<a href={to(`/runs/${a.next.id}`)} title="Open attempt {a.next.k}, run {shortRunId(a.next.id)}">attempt {a.next.k}</a></span>{/if}</span>{/if}{/if}
							{:else}
								<span class="said" class:whole={!e.details?.length} title={e.text}>{e.text}</span>
							{/if}
							{#if e.details?.length}<span class="caret" class:open={detailOpen.has(e.id)} aria-hidden="true">▸</span>{/if}
							{#if queriesOf(e).length}
								<!-- The node's queries open in place, under its line; only "In Statements" changes tab. -->
								<DisclosureButton
									open={expanded.has(e.id)}
									onclick={(ev: MouseEvent) => {
										ev.stopPropagation();
										expanded = toggle(expanded, e.id);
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
										expanded = toggle(expanded, e.id);
									}}
									title="Show this query here">SQL {expanded.has(e.id) ? '▾' : '▸'}</Button
								>
							{/if}
						</div>
					{/if}
				</td>
			</tr>
			{#if detailOpen.has(e.id) && e.details?.length}
				<!-- The row's details, in place: a small key/value table, long text behind "show more". -->
				<tr class="detail">
					<td></td>
					<td colspan={(printed ? 2 : 3) + (grouped ? 1 : 0)}>
						<dl>
							{#each e.details as [k, v], i (i)}<dt>{k}</dt><dd>{v}</dd>{/each}
						</dl>
						{#if e.node?.status === 'failed'}
							{@const before = earlier(e.node)}
							{#if before.length}
								<!-- The job's earlier attempts at this node, each with its own error. -->
								<ul class="earlier" data-testid="earlier-attempts">
									{#each before as b (b.runId)}
										{@const a = attemptOf(b.runId)}
										<li>↳ attempt {a?.k ?? 1}{a?.at ? ` (${formatStamp(a.at)}${a.version != null ? `, v${a.version}` : ''})` : ''}: {b.errorMessage ?? 'loading error…'}</li>
									{/each}
								</ul>
							{/if}
						{/if}
						{#if e.checks?.length}
							<div class="checks-wrap"><CheckList checks={e.checks} runId={e.runId} {statements} onstatement={onquery && e.nodeKey ? (id) => onquery(id, e.nodeKey!) : undefined} /></div>
						{/if}
						{#if e.node && tracebackOf(e.long)}
							<!-- A Python failure in place: the exception and the last of its traceback; the output viewer for the rest. -->
							<div class="inline-wrap"><TracebackPanel detail={tracebackOf(e.long)!} file={e.node.errorLocation?.file ?? null} output={app.client.supports('getNodeOutputIndex') ? to(`/runs/${e.runId}/output/${e.node.nodeKey}?at=error`) : null} onframe={onframe ? (line) => onframe(e.node!.nodeKey, line) : undefined} /></div>
						{:else if e.node?.status === 'failed' && queriesOf(e).some((q) => q.status === 'failed')}
							<!-- A SQL failure in place: the statement as it ran and its error. -->
							{#each queriesOf(e).filter((q) => q.status === 'failed') as q (q.id)}
								<div class="inline-wrap"><QueryPanel statement={q} onstatements={onquery ? () => onquery(q.id, q.nodeKey) : undefined} /></div>
							{/each}
						{:else if e.long && e.node?.errorCode !== CHECK_FAILED_CODE}
							{@const lines = e.long.split('\n')}
							<pre>{longOpen.has(e.id) ? e.long : lines.slice(0, 3).join('\n')}</pre>
							{#if lines.length > 3}<Button variant="link" size="inline" class="text-[12px]" onclick={() => (longOpen = toggle(longOpen, e.id))}>{longOpen.has(e.id) ? 'Show less' : `Show more (${lines.length} lines)`}</Button>{/if}
						{/if}
					</td>
				</tr>
			{/if}
			{#if expanded.has(e.id) && queriesOf(e).length}
				<tr class="detail">
					<td></td>
					<td colspan={(printed ? 2 : 3) + (grouped ? 1 : 0)}>
						{#each queriesOf(e) as q (q.id)}
							<div class="inline-wrap"><QueryPanel statement={q} onstatements={onquery ? () => onquery(q.id, q.nodeKey) : undefined} /></div>
						{/each}
					</td>
				</tr>
			{/if}
	{/snippet}
</DataTable>

<style>
	:global(.log) {
		/* Figures that tick (durations, counts) keep their width, so a row's text never shifts as they change. */
		font-variant-numeric: tabular-nums;
	}
	/* Calmer: no rules between rows, one text size, muted secondary text, room around the toolbar. */
	.log-head {
		position: sticky;
		top: 0;
		z-index: 6;
		background: var(--background);
	}
	.filter-slot {
		height: 26px;
	}
	.filter-slot > :global(.active-filter) {
		height: 100%;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px 12px;
		padding: 10px 24px;
		background: var(--background);
	}
	/* A fixed width, so a label that changes (Levels → Errors, Kinds → audit) moves nothing after it. */
	.filters :global(.menu-trigger) {
		display: inline-flex;
		width: 84px;
		justify-content: space-between;
		overflow: hidden;
		align-items: center;
		gap: 4px;
		padding: 3px 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.filters :global(.menu-trigger:hover) {
		color: var(--foreground);
	}
	:global(.menu-count) {
		margin-left: auto;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.levels {
		display: flex;
		gap: 2px;
	}
	.filters :global(.count) {
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}
	.filters :global(.count.on) {
		color: var(--foreground);
	}
	.filters :global(.count.err) {
		color: var(--sb-error);
	}
	/* Pressed (`sb-pressed`), in the error colour. */
	.filters :global(.count.err.on) {
		--pressed-tone: var(--sb-error);
	}
	.filters :global(.count.warn.on) {
		--pressed-tone: var(--sb-warning);
	}

	.filters :global(.count.warn) {
		color: var(--sb-warning);
	}
	.grow {
		flex: 1;
	}
	:global(.sb-table.log) td {
		border-bottom-color: transparent;
	}
	td {
		padding: 5px 16px;
		border-bottom: 0;
		font-size: 12px;
		vertical-align: top;
	}
	/* Every one-line event is as tall as the tallest (a status tag or a queries button), so the list keeps
	   one row height as lines stream in; an opened row's details and multi-line output still grow. */
	tr:not(.detail) > td {
		height: 32px;
	}
	tr:hover td {
		background: var(--sb-hover);
	}
	tr.error td {
		background: color-mix(in srgb, var(--sb-error) 6%, transparent);
	}
	tr.warn td {
		background: color-mix(in srgb, var(--sb-warning) 4%, transparent);
	}
	td.out {
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		white-space: pre-wrap;
		word-break: break-word;
	}
	/* What a node or sqb wrote to stderr: tinted, so warnings and tracebacks stand out from stdout. */
	tr.stderr td.out {
		background: color-mix(in srgb, var(--sb-warning) 5%, transparent);
		color: color-mix(in srgb, var(--sb-warning) 70%, var(--foreground));
	}
	td.opens {
		cursor: pointer;
	}
	.tagcell {
		padding-right: 0;
		padding-left: 0;
	}
	.tag {
		display: inline-block;
		min-width: 52px;
		padding: 0 6px;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--tone) 12%, transparent);
		color: var(--tone);
		font-size: 11px;
		line-height: 17px;
		text-align: center;
	}
	.code {
		margin: 0 1px;
		padding: 0 4px;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--sb-error) 12%, transparent);
		color: var(--sb-error);
		font-family: var(--font-mono, monospace);
		font-size: 11px;
	}
	.attempt {
		margin-left: 8px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
		white-space: nowrap;
	}
	/* What follows a failed attempt, its retry queued or started: the news on the line, so brighter than the attempt. */
	.attempt .next {
		color: var(--muted-foreground);
	}
	.attempt a {
		color: inherit;
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.earlier {
		margin: 4px 0 0;
		padding: 0;
		list-style: none;
		color: var(--sb-text-muted, var(--sb-text-faint));
		font-size: 12px;
	}
	.caret {
		display: inline-block;
		margin-left: 8px;
		color: var(--sb-text-faint);
		transition: transform 0.12s;
	}
	.caret.open {
		transform: rotate(90deg);
	}
	/* A row's caret and query buttons sit beside its text's first line, centred on it, never wrapped under it. */
	.what {
		display: flex;
		align-items: flex-start;
		gap: 8px;
	}
	/* One event, one line: a long error ends in an ellipsis, whole in its title and when the row opens. */
	.what .said {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* With no details to open, the row is the only place to read it, so it wraps. */
	.what .said.whole {
		overflow: visible;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.what > :global(:not(.said)) {
		display: inline-flex;
		flex: none;
		height: 18px;
		align-items: center;
	}
	.what .caret {
		margin-left: 0;
	}
	tr.detail td {
		padding-top: 0;
		padding-bottom: 10px;
		background: transparent;
	}
	tr.detail:hover td {
		background: transparent;
	}
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 2px 16px;
		margin: 2px 0 0;
		padding: 8px 12px;
		border-left: 2px solid var(--border-subtle);
		color: var(--muted-foreground);
	}
	dt {
		color: var(--sb-text-faint);
	}
	dd {
		margin: 0;
		font-family: var(--font-mono);
		overflow-wrap: anywhere;
		white-space: pre-line;
	}
	pre {
		margin: 6px 0 2px 14px;
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	.node-link {
		color: var(--primary);
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.node-link:hover {
		text-decoration: underline;
	}
	.inline-wrap {
		margin: 8px 0 2px;
		max-width: 980px;
	}
	.checks-wrap {
		margin: 8px 0 0;
		padding: 8px 12px;
		border-left: 2px solid var(--border-subtle);
	}
	.omitted {
		color: var(--primary);
		font-family: var(--font-sans);
	}
	.omitted:hover {
		text-decoration: underline;
	}
	.jobcell {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.member {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.member:hover {
		color: var(--primary);
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.glyph {
		display: inline-block;
		width: 1.1em;
		font-weight: 600;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.stamp {
		color: var(--sb-text-faint);
	}
	.faint {
		color: var(--muted-foreground);
	}
	.nowrap {
		white-space: nowrap;
	}
	a:hover {
		color: var(--primary);
	}
</style>
