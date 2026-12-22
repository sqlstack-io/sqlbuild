<script lang="ts" generics="N extends RunNode, L extends LogLine<N>">
	import { untrack, type Snippet } from 'svelte';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import Button, { buttonVariants } from '@sqlstack/ui-kit/button/button.svelte';
	import { groupedCount } from '@sqlstack/ui-kit/counts';
	import * as DropdownMenu from '@sqlstack/ui-kit/dropdown-menu';
	import { countBy } from '@sqlstack/ui-kit/list/count-by';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import MiddleTruncate from '@sqlstack/ui-kit/list/middle-truncate.svelte';
	import { sameList } from '@sqlstack/ui-kit/list/middle-truncate';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import { cn } from '@sqlstack/ui-kit/utils';
	import { tracebackOf } from '../run-drawers/node-errors';
	import TracebackPanel from '../run-drawers/traceback-panel.svelte';
	import { nodeLabel } from '../run-labels';
	import { suggestTerms, type RunTerm, type TermKind } from '../run-tree/run-terms';
	import type { RunEventLevel, RunNode } from '../runs';
	import { fullStamp } from '../stamps';
	import type { MenuGroup } from '../suggest-menu.svelte';
	import ActiveFilter from './active-filter.svelte';
	import { countsOf, inTimeOrder, perPart, soFarText, type LogLine } from './log';
	import LogFilter, { type FilterOption } from './log-filter.svelte';
	import { describeQuery, holdsText, isError, LEVEL_FILTERS, toggleText, type QuickFilter } from './log-query';
	import type { Attempt, DownloadLine, LogTabHost } from './log-tab';

	// A run's log: its events or what it printed, narrowed by the one filter in its box, each row opening to its details
	// in place. The app says what its filter's words mean (`host`) and adds what its own rows open to.
	let {
		host,
		parts,
		grouped,
		runId,
		printed = $bindable(false),
		memberOf = () => null,
		memory,
		onframe,
		onnode,
		onopenfailure,
		onshownfailures,
		attemptOf = () => null,
		earlier = () => [],
		nodeNames = new Set(),
		runTerms = [],
		tagsOf = () => [],
		query = $bindable(''),
		searchKey = null,
		searchText = () => [],
		extraLines = () => [],
		ownFailure = () => false,
		opened = () => false,
		actions,
		detail,
		failure,
		below
	}: {
		/** What the app adds: its links, clock and output viewer, and what its filter's words mean. */
		host: LogTabHost<L>;
		/**
		 * The log's one filter: the text in its box. The page's quick filters (header figures, Pick chips)
		 * and this tab's Errors chip, Levels and Kinds only write words into it.
		 */
		query?: string;
		/** The log in one part per run, each in time order; a part's array is kept while its run is unchanged. */
		parts: L[][];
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
		/** A group run's member job, by member run, for its Job column. */
		memberOf?: (runId: string) => string | null;
		/** A failed node's row opened: its error is read, if it hasn't been. */
		onopenfailure?: (node: N) => void;
		/** The failed nodes of the rows drawn, whenever they change: their errors are read, if they haven't been. */
		onshownfailures?: (nodes: N[]) => void;
		/** A retried job's attempt at a member run: which it is, of how many, when it started and on which version. */
		attemptOf?: (runId: string) => Attempt | null;
		/** A failed node's earlier attempts in its job, oldest first. */
		earlier?: (node: N) => N[];
		/** The run's node names, lower case: `node:` with one of them is that node alone, logged yet or not. */
		nodeNames?: ReadonlySet<string>;
		/** The run's jobs, nodes, tags and states with their counts, which a bare word in the filter offers. */
		runTerms?: readonly RunTerm[];
		/** A node's tags, for `tag:`. */
		tagsOf?: (nodeKey: string) => readonly string[];
		/** What `searchText` reads besides a row: the filter searches again when it is another one. */
		searchKey?: unknown;
		/** What a typed word searches of a row besides its own text, such as its queries. */
		searchText?: (e: L) => string[];
		/** The lines the download writes under a row's own, each made with `line`. */
		extraLines?: (e: L, line: DownloadLine) => string[];
		/** Whether an opened row shows `failure` in place of its long text. */
		ownFailure?: (e: L) => boolean;
		/** Whether a row lists `below` under it. */
		opened?: (e: L) => boolean;
		/** The app's own buttons beside a row's text, after its caret. */
		actions?: Snippet<[L]>;
		/** What an opened row shows after its facts and earlier attempts. */
		detail?: Snippet<[L]>;
		/** A failed row's failure as the app draws it, where `ownFailure` says it has one. */
		failure?: Snippet<[L]>;
		/** What a row lists under it, where `opened` says so. */
		below?: Snippet<[L]>;
	} = $props();

	// The app's clock, held once: a running row reads its `now` on every tick, and reading it through the `host` prop
	// there would cost each row drawn a call more per tick, which the run page's idle budget counts.
	// svelte-ignore state_referenced_locally
	const clock = host.clock;

	// The levels, each its own button: one level at a time, pressed again for every level. Errors and
	// warnings carry their counts; debug shows only when the run logged some.
	const LEVELS: { value: RunEventLevel; quick: QuickFilter; label: string }[] = [
		{ value: 'error', quick: LEVEL_FILTERS.errors, label: 'Errors' },
		{ value: 'warn', quick: LEVEL_FILTERS.warnings, label: 'Warnings' },
		{ value: 'info', quick: LEVEL_FILTERS.info, label: 'Info' },
		{ value: 'debug', quick: LEVEL_FILTERS.debug, label: 'Debug' }
	];
	// One source of truth: the filter text. The level buttons and the Kinds menu only write
	// `level:` and `kind:` into it.
	// Back to the page restores the log as it was: its filter, stream and open rows.
	const mem = <T>(key: string, fallback: T): T => (memory && key in memory ? (memory[key] as T) : fallback);
	// Long printed blocks fold to their first lines.
	const FOLD = 4;
	// svelte-ignore state_referenced_locally
	let open = $state<Set<string>>(new Set(mem<string[]>('logFolded', [])));

	// Events | Output: the run's events, or what the run and its nodes printed (`printed`).
	// What the tab reads from each part (its rows in the stream shown, the values the filter suggests, the
	// level counts) is kept with the part, so a live update reads again only the runs it moved.
	const hasOutput = $derived(parts.some((p) => countsOf(p).output > 0));
	const entryCount = $derived(parts.reduce((sum, p) => sum + p.length, 0));
	const jobOf = (e: L) => e.jobKey ?? memberOf(e.runId);
	const inMode = (e: L) => (printed ? e.category === 'output' : e.category !== 'output');
	type Facets = { rows: L[]; kinds: Set<string>; outcomes: Set<string>; levels: Set<string>; levelCounts: Map<string, number>; nodes: Set<string>; jobs: Set<string>; streams: Set<string> };
	const facetsOf = perPart((part: L[]): Facets => {
		const rows = part.filter(inMode);
		const f: Facets = { rows, kinds: new Set(), outcomes: new Set(), levels: new Set(), levelCounts: new Map(), nodes: new Set(), jobs: new Set(), streams: new Set() };
		for (const e of part) {
			if (e.nodeKey) f.nodes.add(nodeLabel(e.nodeKey));
			const job = jobOf(e);
			if (job) f.jobs.add(job);
			if (e.stream) f.streams.add(e.stream);
		}
		for (const e of rows) {
			f.kinds.add(host.kindOf(e));
			const outcome = host.outcomeOf(e);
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
	// `kind:` is what a row is and `outcome:` how it ended, each in the app's words (`host`).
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
	const holds = (e: L, t: Term) => {
		if (!t.value) return true;
		// A whole node name, as a node's link writes it, is that node; part of a name is every node holding it, as Find reads it.
		if (t.key === 'node') return !!e.nodeKey && (nodeNames.has(t.value) ? nodeLabel(e.nodeKey).toLowerCase() === t.value : nodeLabel(e.nodeKey).toLowerCase().includes(t.value));
		// A whole tag of the run is that tag, as its suggestion counts it; part of one is every tag holding it.
		if (t.key === 'tag') return !!e.nodeKey && tagsOf(e.nodeKey).some((tag) => (runTags.has(t.value) ? tag.toLowerCase() === t.value : tag.toLowerCase().includes(t.value)));
		if (t.key === 'kind') return t.value.split(',').includes(host.kindOf(e));
		// `outcome:failed,cancelled` is any of them.
		if (t.key === 'outcome') return t.value.split(',').includes(host.outcomeOf(e) ?? '');
		if (t.key === 'level') return t.value === 'error' ? isError(e) : e.level === (t.value === 'warning' ? 'warn' : t.value);
		if (t.key === 'job') return jobOf(e)?.toLowerCase() === t.value;
		if (t.key === 'stream') return e.stream === t.value;
		return [e.nodeKey ?? '', e.text, e.title, ...searchText(e)].join(' ').toLowerCase().includes(t.value);
	};
	const matchesExcept = (e: L, skip: string | null) => terms.every((t) => t.key === skip || holds(e, t)) && (!printed || stream === 'all' || e.stream === stream);
	const termValue = (key: string) => terms.find((t) => t.key === key && t.value)?.value ?? null;
	const kind = $derived(termValue('kind') ?? 'all');
	/** The one "Showing …" line, read from the text alone: typed or clicked, the same words read the same. */
	const showing = $derived(describeQuery(query, host.quick));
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
			{ prefix: 'kind', hint: host.kindsHint, values: kindValues },
			{ prefix: 'outcome', hint: host.outcomesHint, values: host.outcomes.filter((o) => outcomes.has(o)) },
			{ prefix: 'level', hint: 'error, warn, info', values: valuesOf((f) => f.levels) },
			{ prefix: 'job', hint: 'a member job', values: grouped ? valuesOf((f) => f.jobs) : [] },
			{ prefix: 'stream', hint: 'stdout or stderr', values: printed ? valuesOf((f) => f.streams) : [] },
			{ prefix: 'tag', hint: "a node's tag", values: runTerms.filter((t) => t.kind === 'tag').map((t) => t.value) }
		];
	});
	const KEY_OF: Partial<Record<TermKind, string>> = { job: 'job', node: 'node', tag: 'tag' };
	/** A bare word's suggestions from the run, written in the filter's words: a state is what its header figure writes, so it shows only its nodes. */
	function bare(word: string): MenuGroup[] {
		const outcomes = new Set(valuesOf((f) => f.outcomes));
		const kinds: TermKind[] = [...(grouped ? (['job'] as const) : []), 'node', 'tag', ...(printed ? [] : (['state'] as const))];
		return suggestTerms(runTerms, word, kinds).map((g) => ({
			name: g.name,
			items: g.items.flatMap((t) => {
				if (t.kind !== 'state') return [{ text: `${KEY_OF[t.kind]}:${t.value}`, count: t.count }];
				const text = host.states[t.value];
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
		if (memory) Object.assign(memory, { logStream: stream, logFolded: [...open], logDetails: [...detailOpen], logLong: [...longOpen] });
	});

	/** Each part's rows the filter leaves, and its counts for each Kinds choice (what the rest of the filter leaves). */
	const filteredOf = perPart((part: L[]) => {
		const rows = facetsOf(part, printed).rows;
		return { shown: rows.filter((e) => matchesExcept(e, null)), kinds: countBy(rows.filter((e) => matchesExcept(e, 'kind')), (e): string => host.kindOf(e)) };
	});
	/** What the filtered rows depend on besides the part: a new one whenever any of it changes. */
	// What the app adds to a search matters only to a typed word, which searches it too.
	const filterKey = $derived({ terms, printed, stream, search: terms.some((t) => t.key === 'text') ? searchKey : null });
	const filtered = $derived.by(() => {
		const key = filterKey;
		return parts.map((p) => filteredOf(p, key));
	});
	const shown = $derived(inTimeOrder(filtered.map((f) => f.shown)));
	const kindCounts = $derived(sumCounts(filtered.map((f) => f.kinds)));
	const kindOptions = $derived([{ value: 'all', label: 'All kinds', count: [...kindCounts.values()].reduce((a, b) => a + b, 0) }, ...kindValues.map((k) => ({ value: k, label: k, count: kindCounts.get(k) ?? 0 }))]);
	function toggle<T>(set: Set<T>, value: T): Set<T> {
		const next = new Set(set);
		if (next.has(value)) next.delete(value);
		else next.add(value);
		return next;
	}

	function download() {
		const line: DownloadLine = (at, run, level, nodeKey, text) => [at, grouped ? run : null, level, nodeKey ?? '', text].filter((v) => v !== null).join('\t');
		// What the app writes under a row, such as a node's queries, follows it.
		const text = shown.flatMap((e) => [line(e.at, e.runId, e.level, e.nodeKey, e.since ? `${e.text} · ${soFarText(e.since, clock.now)}` : e.text), ...extraLines(e, line)]).join('\n');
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
		const read: N[] = [];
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
		{ id: 'node', label: 'Node', resize: { key: host.keys.node, fit: nodeFitNames, min: 120, cap: 420, max: 900 } },
		// A group run's member job, its own column: a link to that job's run.
		...(grouped ? [{ id: 'job', label: 'Job', resize: { key: host.keys.job, fit: jobNames, min: 100, cap: 280, max: 600 } }] : []),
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
					<td class="jobcell">{#if memberOf(e.runId)}<a class="member" href={host.to(`/runs/${e.runId}`)} aria-label={memberOf(e.runId)} title="{memberOf(e.runId)}: open its run {shortRunId(e.runId)}"><MiddleTruncate text={memberOf(e.runId)!} title={null} /></a>{:else if e.jobKey}<span class="member"><MiddleTruncate text={e.jobKey} /></span>{/if}</td>
				{/if}
				{#if !printed}<td class="tagcell">{#if e.tag && !e.tag.repeats}<span class="tag" style:--tone={e.tag.tone}>{e.tag.text}</span>{/if}</td>{/if}
				<td class:out={e.stream} class:opens={!!e.details?.length} onclick={() => {
						if (!e.details?.length) return;
						detailOpen = toggle(detailOpen, e.id);
						if (detailOpen.has(e.id) && e.node?.status === 'failed') onopenfailure?.(e.node);
					}}>
					{#if e.omitted && e.nodeKey}
						<!-- The live view is capped: earlier lines are in the paged viewer, not here. -->
						{@const viewer = host.outputHref(e.runId, e.nodeKey)}
						{#if viewer}<a class="omitted" href={viewer}>+{groupedCount(e.omitted)} lines · open in viewer →</a>{:else}<span class="omitted">+{groupedCount(e.omitted)} lines</span>{/if}
					{:else if e.stream}
						{@const lines = e.text.split('\n')}
						<span title={e.title}>{open.has(e.id) || lines.length <= FOLD ? e.text : lines.slice(0, FOLD).join('\n')}</span>
						{#if lines.length > FOLD}<Button variant="link" size="inline" class="mt-0.5 flex font-sans text-[11.5px]" onclick={() => (open = toggle(open, e.id))}>{open.has(e.id) ? 'Show less' : `Show all ${lines.length} lines`}</Button>{/if}
					{:else}
						<!-- What happened, wrapping on the left; its caret and the app's buttons beside its first line. -->
						<div class="what">
							{#if e.category === 'nodes' && e.id.startsWith('node-')}
								<!-- A node's outcome line: its glyph in its colour, then what it did. -->
								{@const said = e.since ? `${e.text} · ${soFarText(e.since, clock.now)}` : e.text}
								<!-- A failed node's code is a tag beside its message, which reads on from it. -->
								{@const code = e.code ? `[${e.code}]` : ''}
								{@const at = code ? said.indexOf(code) : -1}
								<span class="said" class:whole={!e.details?.length} title={said}><b class="glyph" style:color={e.tone}>{said.slice(0, 1)}</b>{#if at > 0}{said.slice(1, at)}<span class="code" data-testid="error-code">{e.code}</span>{said.slice(at + code.length)}{:else}{said.slice(1)}{/if}</span>
								{#if e.node?.status === 'failed'}{@const a = attemptOf(e.runId)}{#if a}<span class="attempt" data-testid="row-attempt">attempt {a.k}/{a.n}{#if a.next?.queued}<span class="next">{` → retry queued${a.next.position !== null ? ` #${a.next.position}` : ''}`}</span>{:else if a.next}<span class="next">{' → '}<a href={host.to(`/runs/${a.next.id}`)} title="Open attempt {a.next.k}, run {shortRunId(a.next.id)}">attempt {a.next.k}</a></span>{/if}</span>{/if}{/if}
							{:else}
								<span class="said" class:whole={!e.details?.length} title={e.text}>{e.text}</span>
							{/if}
							{#if e.details?.length}<span class="caret" class:open={detailOpen.has(e.id)} aria-hidden="true">▸</span>{/if}
							{@render actions?.(e)}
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
						{@render detail?.(e)}
						{#if e.node && tracebackOf(e.long)}
							{@const output = host.outputHref(e.runId, e.node.nodeKey)}
							<!-- A Python failure in place: the exception and the last of its traceback; the output viewer for the rest. -->
							<div class="inline-wrap"><TracebackPanel detail={tracebackOf(e.long)!} file={e.node.errorLocation?.file ?? null} output={output ? `${output}?at=error` : null} onframe={onframe ? (line) => onframe(e.node!.nodeKey, line) : undefined} /></div>
						{:else if ownFailure(e)}
							<!-- The app's own failure in place, such as a statement as it ran and its error. -->
							{@render failure?.(e)}
						{:else if e.long && host.plainLong(e)}
							{@const lines = e.long.split('\n')}
							<pre>{longOpen.has(e.id) ? e.long : lines.slice(0, 3).join('\n')}</pre>
							{#if lines.length > 3}<Button variant="link" size="inline" class="text-[12px]" onclick={() => (longOpen = toggle(longOpen, e.id))}>{longOpen.has(e.id) ? 'Show less' : `Show more (${lines.length} lines)`}</Button>{/if}
						{/if}
					</td>
				</tr>
			{/if}
			{#if opened(e)}
				<!-- What the app lists under the row, such as a node's queries. -->
				<tr class="detail">
					<td></td>
					<td colspan={(printed ? 2 : 3) + (grouped ? 1 : 0)}>{@render below?.(e)}</td>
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
	/* A fixed width, so a label that changes (Kinds → one kind's name) moves nothing after it. */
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
	/* Every one-line event is as tall as the tallest (a status tag or one of the app's buttons), so the list keeps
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
	/* What a node or the run wrote to stderr: tinted, so warnings and tracebacks stand out from stdout. */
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
	/* A row's caret and the app's buttons sit beside its text's first line, centred on it, never wrapped under it. */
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
