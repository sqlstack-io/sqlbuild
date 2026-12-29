<script lang="ts">
	import CheckList from '@sqlstack/dagnet-ui/check-list.svelte';
	import { openRow, to } from '$lib/paths';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { opensCheck, type Check, type CheckAttachment } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import ChoiceFilter from '@sqlstack/ui-kit/list/choice-filter.svelte';
	import { planHref, selectorOf } from '$lib/run/command';
	import { app } from '$lib/state/app.svelte';
	import { useChecks } from '$lib/state/checks.svelte';
	import { attachmentLabel, evaluationModeHelp, evaluationModeLabel, runScopePhaseHelp, runScopePhaseLabel } from '$lib/build-area/labels';
	import { ignoredFailure, kindLabel, outcomeOf, parseOutcomeFilter, type OutcomeFilter } from '@sqlstack/dagnet-ui/checks';
	import { countBy } from '@sqlstack/ui-kit/list/count-by';
	import { matchesAny, readValues } from '@sqlstack/ui-kit/list/choice';
	import SelectionBar from '@sqlstack/dagnet-ui/selection/selection-bar.svelte';
	import { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';
	import { readSelectionParams } from '@sqlstack/dagnet-ui/selection/command';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';

	/** The list's audit columns, Attached to sharing the room left with the check's name rather than taking a set share, so the list fits a 1,440 px window beside a sidebar widened by a long location name. */
	const DETAIL_COLUMNS: TableColumn[] = [
		{ id: 'node', label: 'Attached to', minWidth: 140 },
		{ id: 'severity', label: 'Severity', width: '80px' },
		{ id: 'phase', label: 'Scope', width: '120px', truncate: false },
		{ id: 'mode', label: 'Result type', width: '110px', truncate: false }
	];

	const checks = useChecks();
	const all = $derived(checks.data ?? []);

	let query = $state(page.url.searchParams.get('q') ?? '');
	let outcomeFilter = $state<OutcomeFilter>(parseOutcomeFilter(page.url.searchParams.get('outcome')));
	let attachment = $state<CheckAttachment[]>([]);
	// The nodes checked: a selection, as `sqb` reads one. Older links name nodes with `?node=a&node=b`;
	// a bare name selects that node, so they become the selection.
	const linked = readSelectionParams(page.url.searchParams);
	const selection = createSelection({ url: true, initial: linked.select || linked.exclude ? linked : { select: readValues(page.url.searchParams, 'node').join(' '), exclude: '' }, replaces: ['node'] });
	const attachmentSet = $derived(new Set(attachment));

	const bucket = (c: Check): Exclude<OutcomeFilter, 'all' | 'ignored'> => {
		const o = outcomeOf(c);
		return o === 'fail' || o === 'error' ? 'failing' : o === 'warn' ? 'warn' : o === 'pass' ? 'pass' : 'other';
	};

	const filtered = $derived(
		all.filter((c) => {
			if (outcomeFilter === 'ignored' ? !ignoredFailure(c) : outcomeFilter !== 'all' && bucket(c) !== outcomeFilter) return false;
			if (!matchesAny(attachmentSet, c.attachment)) return false;
			if (!selection.hasName(c.node)) return false;
			const q = query.trim().toLowerCase();
			return !q || [c.name, c.node ?? '', c.column ?? '', kindLabel(c)].some((s) => s.toLowerCase().includes(q));
		})
	);
	const byBucket = $derived(countBy(all, bucket));
	const counts = $derived({
		all: all.length,
		failing: byBucket.get('failing') ?? 0,
		ignored: all.filter(ignoredFailure).length,
		warn: byBucket.get('warn') ?? 0,
		pass: byBucket.get('pass') ?? 0,
		other: byBucket.get('other') ?? 0
	});
	const byAttachment = $derived(countBy(all, (c) => c.attachment));
	const byNode = $derived(countBy(all, (c) => c.node));
	const outcomeOptions: { value: OutcomeFilter; label: string }[] = [
		{ value: 'all', label: 'All' },
		{ value: 'failing', label: 'Failing' },
		{ value: 'ignored', label: 'Ignored failures' },
		{ value: 'warn', label: 'Warning' },
		{ value: 'pass', label: 'Passing' },
		{ value: 'other', label: 'Skipped' }
	];
	const nodes = $derived([...new Set(all.map((c) => c.node).filter((n): n is string => !!n))].sort());

	// A check-only run (`sqb audit`) over the nodes the visible checks attach to.
	const runSelection = $derived([...new Set(filtered.map((c) => c.node).filter((n): n is string => !!n))]);
	const linksNodes = $derived(app.client.supports('getCatalogNode'));
</script>

<AppTopbar title="Checks">
	<RefreshButton onclick={() => checks.refresh()} />
	{#if app.client.supports('launchAdhocRun')}<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref(filtered.length === all.length ? [] : runSelection.map(selectorOf), 'audit')))}><PlayIcon class="size-3.5 fill-current stroke-none" />Run checks</GatedButton>{/if}
</AppTopbar>

<SelectionBar {selection} names={nodes.map((n) => ({ value: n, hint: '', count: byNode.get(n) ?? 0 }))} total={nodes.length} build={false} />
<ListToolbar
	loading={checks.data === undefined}
	bind:query
	placeholder="Search checks"
	total="{counts.pass} of {counts.all} passing"
	counts={[
		{ tone: 'var(--sb-warning)', count: counts.warn, label: 'warning' },
		{ tone: 'var(--sb-error)', count: counts.failing, label: 'failing' }
	]}
>
	{#snippet filters()}
		<SegmentedFilter loading={checks.data === undefined} bind:value={outcomeFilter} options={outcomeOptions.map((o) => ({ ...o, count: counts[o.value] }))} />
		<ChoiceFilter multiple label="Attached to" bind:values={attachment} options={(['model', 'source', 'seed', 'end'] as CheckAttachment[]).map((a) => ({ value: a, label: attachmentLabel[a], count: byAttachment.get(a) ?? 0 }))} />
	{/snippet}
</ListToolbar>

<CheckList {checks} {filtered} now={app.now} {opensCheck} {openRow} {to} detailColumns={DETAIL_COLUMNS}>
	{#snippet details(c)}
		<td title={c.node ? `${c.node}${c.column ? `.${c.column}` : ''}` : undefined}>
			{#if c.node}{#if linksNodes}<a href={to(`/catalog/${c.node}`)} class="link">{c.node}</a>{:else}<span>{c.node}</span>{/if}{#if c.column}<span class="muted">.{c.column}</span>{/if}
			{:else}<span class="muted">{attachmentLabel[c.attachment]}</span>{/if}
		</td>
		<td class="muted capitalize">{c.severity}</td>
		<td class="muted" title={runScopePhaseHelp[c.runScopePhase]}>{runScopePhaseLabel[c.runScopePhase]}</td>
		<td class="muted" title={evaluationModeHelp[c.evaluationMode]}>{evaluationModeLabel[c.evaluationMode]}</td>
	{/snippet}
</CheckList>
