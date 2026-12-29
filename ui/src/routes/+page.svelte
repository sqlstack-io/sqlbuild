<script lang="ts">
	import { untrack } from 'svelte';
	import { newRequestId } from '$lib/browser/request-id';
	import { plural, noun } from '$lib/format/plural';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { to } from '$lib/paths';
	import { goto } from '$app/navigation';
	import HammerIcon from '@lucide/svelte/icons/hammer';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { errorMessage, requestedLabel } from '$lib/platform/labels';
	import ActionStatus from '$lib/components/platform/action-status.svelte';
	import OverviewView from '@sqlstack/dagnet-ui/overview.svelte';
	import type { FolderRows } from '@sqlstack/dagnet-ui/overview';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	import { readTimeline } from '$lib/operate/timeline';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { catalogNodes, useCatalogNodes } from '$lib/state/catalog.svelte';
	import { folderCatalogHref, folderSelections } from '$lib/selection/folders';
	import { overviewGroups } from '$lib/api/http-overview';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { runStatusLabel } from '$lib/status';
	import { attentionViews, causeSettling, causesHandled } from '$lib/build-area/attention';
	import { DEMO, type AttentionItem, type CatalogNode, type Overview } from '$lib/api';
	import { throttled } from '$lib/state/throttle';
	import { CLEARED_REASON, acknowledgementOf, clearedWithdrawalId, judgedRead, snoozeWords, type JudgedRead } from '@sqlstack/dagnet-ui/attention-conditions';
	import { withdrawalsDue } from '$lib/build-area/conditions';
	import { nodeChangeLine } from '$lib/build-area/changes';
	import { cappedFolders } from '@sqlstack/dagnet-ui/catalog/folders';
	import { recentDeployRows } from '@sqlstack/dagnet-ui/changes';
	import { pagesBeyondTarget } from '$lib/nav';
	import { CREDIT_PRICE_HINT, costTitle, formatQueryCost, reportsCost } from '$lib/operate/cost';

	const catalog = useCatalogNodes();
	// Node states change with every build, many a second in a large run, so the overview takes the shared
	// listing at once when it first arrives, is read again or its target changes, and node state changes at most
	// every 3 s: a burst of them is one read of the overview, and the reads behind it are held until their own signals.
	type TakenNodes = { nodes: CatalogNode[] | undefined; error: string | null; scopeKey: string | null };
	const takenNow = (): TakenNodes => ({ nodes: catalog.data, error: catalog.error, scopeKey: catalogNodes.view.scopeKey ?? null });
	let taken = $state.raw<TakenNodes>(untrack(takenNow));
	const grouping = $derived(overviewGroups(taken.nodes ?? []));
	const folderSelection = $derived(folderSelections(taken.nodes ?? [], grouping.byKey));
	const takeLater = throttled(async () => void (taken = untrack(takenNow)), 3_000);
	let listing = false;
	$effect(() => {
		const now = takenNow();
		const loading = catalog.loading;
		untrack(() => {
			const listed = listing && !loading;
			listing = loading;
			if (!taken.nodes || taken.scopeKey !== now.scopeKey || now.error !== taken.error || (listed && now.nodes !== taken.nodes)) {
				takeLater.cancel();
				taken = now;
			} else if (now.nodes !== taken.nodes) takeLater.request();
		});
	});
	$effect(() => () => takeLater.cancel());
	// Whether a read now would show the nodes as listed: the taken listing is the shared one, and no listing read is
	// under way. A read from an older listing, such as one taken during a sync, can't show a condition cleared.
	const nodesCurrent = $derived(taken.nodes === catalog.data && !catalog.loading);
	// Replaced whole on each read, never changed in place: kept raw, so its lists of nodes aren't made reactive.
	// Reads again when the taken listing changes; until it is held the overview waits for it rather than
	// listing every node a second time.
	// Each read is noted with its scope and whether node state had settled (no sync running, the last one
	// succeeded, and its nodes the current listing) when it began, so cleared acknowledgements are judged only
	// from a read that can show them.
	let lastRead = $state.raw<JudgedRead<Overview> | null>(null);
	/** When Refresh was pressed (`performance.now()`): the checks are read again rather than taken as held. */
	let refreshedAt = -Infinity;
	const overview = createResource((client, scope) => {
		const { nodes, error, scopeKey } = taken;
		if (!nodes && !error) return new Promise<never>(() => {});
		// The shared listing can still hold the previous target's nodes for a moment after a switch.
		if (nodes && scopeKey !== scope.locationId) return new Promise<never>(() => {});
		const nodesSettled = untrack(() => {
			const sync = app.warehouseSync;
			return nodesCurrent && (!client.supports('getWarehouseSync') || (sync !== null && !sync.syncing && !sync.lastError));
		});
		return client.overview(scope, nodes, refreshedAt).then((read) => {
			if (!read) return read;
			const readId = newRequestId();
			const marked = { ...read, readId };
			lastRead = { overview: marked, readId, scopeKey: scope.locationId, nodesSettled };
			return marked;
		});
	}, ['runs', 'checks', 'snapshot', 'platform_events', 'triggers'], { raw: true });
	// The attention list names a sync that keeps failing or has stopped: read again when it starts or stops failing,
	// or stops retrying, not on every report of a running sync.
	let syncFailing: string | null = null;
	$effect(() => {
		const sync = app.warehouseSync;
		if (!sync) return;
		const failing = sync.failing ? `${sync.failing.since}|${sync.failing.halted}` : '';
		const before = syncFailing;
		syncFailing = failing;
		if (before !== null && before !== failing) untrack(() => overview.refresh());
	});
	const data = $derived(overview.data ?? null);
	// Null data means the person may view only part of the target, so the page offers others instead.
	// A reload keeps the previous data, so only a settled, error-free null counts.
	const partial = $derived(overview.data === null && !overview.loading && !overview.error);
	const otherPages = $derived(pagesBeyondTarget(app.client, app.capabilities));

	// Acknowledged or undone here, and saved, while the Overview reads again: the item moves at once rather
	// than after the whole Overview is rebuilt, which on a large project takes a while. What it caused moves
	// with it: a queued run stays under its unresponsive cause only while that cause is open. Only a cause changes
	// that grouping, so the alerts are rebuilt when a cause is acknowledged here, not on every acknowledgement.
	let settling = $state<ReadonlyMap<string, boolean>>(new Map());
	const isHandled = (item: AttentionItem, key: string) => settling.get(key) ?? !!acknowledgementOf(item);
	const causesSettled = $derived(causeSettling(data?.attention ?? [], settling));
	const viewed = $derived(attentionViews(data?.attention ?? [], app.now, catalogNodes.view.changedBuild, causesHandled(causesSettled)));
	// A run is acknowledged for good; an ongoing condition until it changes (see dagnet-ui's attention-conditions).
	const conditionFor = (item: AttentionItem) => ('condition' in item ? (item.condition ?? null) : null);
	// The server's snooze: 24 hours unless it says otherwise; null when acknowledgements have no time limit.
	const snoozeSeconds = $derived(data?.attentionSnoozeSeconds === undefined ? 86_400 : data.attentionSnoozeSeconds);
	const ACK_HELP = $derived({
		run: 'Hide this from the attention list for everyone viewing this target. It stays under Acknowledged, where anyone can undo it.',
		condition: `Hide this from the attention list for everyone viewing this target, until it changes: it gets worse, or clears and comes back${snoozeSeconds === null ? '' : `, or after ${snoozeWords(snoozeSeconds)}`}. It stays under Acknowledged, where anyone can undo it.`
	});
	const handledLabel = (until: string | null | undefined) =>
		until === undefined ? 'for good' : until === null ? 'hidden until it changes' : `hidden until it changes, or until ${formatStamp(until).slice(5, 16)}`;
	/** An acknowledged item's line; one just acknowledged here shows as the server will list it. */
	const acknowledgedLine = (item: AttentionItem) => {
		const ack = acknowledgementOf(item) ?? { by: 'you', at: new Date(app.now).toISOString(), until: 'acknowledged' in item ? undefined : snoozeSeconds === null ? null : new Date(app.now + snoozeSeconds * 1000).toISOString() };
		return `Acknowledged by ${ack.by} · ${formatAgo(ack.at, app.now)} · ${handledLabel(ack.until)}`;
	};
	const canAck = (item: AttentionItem) => ('acknowledged' in item ? canAcknowledge : !!conditionFor(item) && canAcknowledgeConditions);
	// Acknowledged problems no longer need attention: they leave the count and the banner's tone.
	const issues = $derived(viewed.filter(({ item, view }) => !isHandled(item, view.key)));
	const handled = $derived(viewed.filter(({ item, view }) => isHandled(item, view.key)));
	let acknowledging = $state<string | null>(null);
	let acknowledgeError = $state<string | null>(null);
	/** Acknowledges an item, or undoes that: a run by its ID, a condition as it looks now. */
	let resuming = $state<string | null>(null);
	/** Each Resume's outcome where it was clicked: requested at, or why it couldn't be. */
	let resumed = $state<Record<string, { at: number; cause: string | null }>>({});
	const resumeTitle = 'The item leaves the list once the sync works.';
	/** Restart a run-history sync that failed reads stopped; the attention item clears once a sync succeeds. */
	async function resume(key: string) {
		const scope = app.scope;
		if (!scope || resuming) return;
		resuming = key;
		acknowledgeError = null;
		try {
			await app.client.requestWarehouseSync(scope);
			resumed[key] = { at: Date.now(), cause: null };
		} catch (error) {
			resumed[key] = { at: Date.now(), cause: errorMessage(error) };
		} finally {
			resuming = null;
		}
	}

	async function acknowledge(item: AttentionItem, key: string, acknowledged: boolean) {
		const scope = app.scope;
		const condition = conditionFor(item);
		if (!scope || acknowledging) return;
		acknowledging = key;
		acknowledgeError = null;
		try {
			if ('acknowledged' in item) await app.client.acknowledgeRun(scope, item.run.id, acknowledged);
			else if (condition) await app.client.acknowledgeCondition(scope, condition.key, condition.shape, acknowledged);
		} catch (error) {
			// Only the acknowledgement itself failing is an error; it then stays where it was.
			acknowledgeError = error instanceof Error ? error.message : String(error);
			return;
		} finally {
			acknowledging = null;
		}
		// Saved: it moves now, and stays moved until the Overview has been read again. A failed read is the
		// Overview's own error, not the acknowledgement's.
		settling = new Map([...settling, [key, acknowledged]]);
		overview.refresh();
	}
	// An acknowledged condition that has cleared is withdrawn, so if it comes back it shows as new. Only from
	// a complete read (the overview lists only what it could see in full) and never while node state is
	// syncing or its last sync failed, when nodes out of date may just not be known yet. Every viewer sends
	// the same event, which the server applies once; runs are acknowledged for good and never withdrawn.
	// The first read on opening the page usually begins before the sync status arrives, so it can't be
	// judged for nodes out of date; once node state is known to have settled, and the Overview holds the current
	// listing, that read is taken again once.
	const reread = new WeakSet<object>();
	$effect(() => {
		const read = lastRead;
		const sync = app.warehouseSync;
		if (!read || read.nodesSettled || read.scopeKey !== app.scope?.locationId) return;
		if (!sync || sync.syncing || sync.lastError || !nodesCurrent || reread.has(read)) return;
		reread.add(read);
		untrack(() => overview.refresh());
	});
	const withdrawn = new Set<string>();
	$effect(() => {
		const scope = app.scope;
		const read = judgedRead(lastRead, { shown: data, scopeKey: scope?.locationId ?? null, failed: !!overview.error });
		const due = read ? withdrawalsDue(read.overview.clearedAcknowledgements, { failed: false, syncing: !read.nodesSettled }) : [];
		if (!scope || !canAcknowledgeConditions || !due.length) return;
		untrack(() => {
			for (const ack of due) {
				const eventId = clearedWithdrawalId(ack);
				if (withdrawn.has(eventId)) continue;
				withdrawn.add(eventId);
				const automatic = { eventId, reason: CLEARED_REASON, withdraws: ack.eventId };
				void app.client.acknowledgeCondition(scope, ack.key, ack.shape, false, automatic).catch(() => withdrawn.delete(eventId));
			}
		});
	});
	// A new read of the Overview holds every saved acknowledgement, so nothing is settling any more.
	$effect(() => {
		void data;
		untrack(() => {
			if (settling.size) settling = new Map();
		});
	});
	const staleListed = $derived(issues.some(({ item }) => item.kind === 'stale_models'));
	// Until the first read settles there is nothing to judge, so no attention panel or line shows.
	const loaded = $derived(data !== null);
	// The panel shows only while something needs attention; its edge takes the worst item's tone, and stays
	// muted, as the rows' icons are, when only notes are open.
	const healthTone = $derived(
		issues.some((i) => i.view.tone === 'error')
			? 'var(--sb-error)'
			: issues.some((i) => i.view.tone === 'warning')
				? 'var(--sb-warning)'
				: issues.some((i) => i.view.tone === 'stale')
					? 'var(--sb-stale)'
					: 'var(--muted-foreground)'
	);
	const latest = $derived(data?.latestRun ?? null);
	const latestText = $derived(latest ? `Last run ${runStatusLabel[latest.status].toLowerCase()} ${formatAgo(latest.endedAt, app.now)}` : 'No runs yet');
	const m = $derived(data?.metrics);
	const finished = $derived(m ? m.runs24h.success + m.runs24h.warn + m.runs24h.failed : 0);
	const successRate = $derived(m && finished ? Math.round(((m.runs24h.success + m.runs24h.warn) / finished) * 100) : null);
	// The last 7 days' query cost, for locations whose adapter reports cost and once any run has some.
	const showCost = $derived(reportsCost(app.location?.target.adapter) && app.client.supports('getCostSummary'));
	const costWeek = createResource((client, scope) => (showCost ? client.getCostSummary(scope, 7).catch(() => null) : Promise.resolve(null)), ['runs', 'warehouse_sync', 'snapshot']);
	const weekCost = $derived(costWeek.data?.runs ? costWeek.data : null);
	const groups = $derived(data?.groups ?? []);
	// At most eight folders, most urgent first; the catalog's folder view lists them all.
	const folders = $derived(cappedFolders(groups, grouping.by === 'Folder' ? undefined : groups.length));
	const ALL_FOLDERS_HREF = '/catalog?view=folders';
	const deployRows = $derived(recentDeployRows(data?.recentChanges ?? []));
	// Parts without a server read stay hidden rather than showing zeros, and wait for the read so they don't appear and vanish.
	const showGroups = $derived(!!data?.groups?.length);
	const showTimeline = $derived(app.client.supports('timeline'));
	const canAcknowledge = $derived(app.client.supports('acknowledgeRun'));
	const canAcknowledgeConditions = $derived(app.client.supports('acknowledgeCondition'));
	const canDismissSkips = $derived(app.client.supports('dismissSkippedEvents'));
	const DISMISS_HELP = 'Stop listing these skipped events for everyone; they stay in the problem history';
	let dismissing = $state<string | null>(null);
	/** Dismiss a target's skipped stored events for good; the Overview reads again without them. */
	async function dismissSkips(key: string, storageIds: number[]) {
		const scope = app.scope;
		if (!scope || dismissing) return;
		dismissing = key;
		acknowledgeError = null;
		try {
			await app.client.dismissSkippedEvents(scope, storageIds);
			overview.refresh();
		} catch (error) {
			acknowledgeError = errorMessage(error);
		} finally {
			dismissing = null;
		}
	}
	const FAILING_CHECKS_HREF = '/checks?outcome=failing';
	// The demo selects nothing, so a folder's row opens no catalog of it.
	const folderRows = $derived<FolderRows | null>(
		showGroups ? { ...folders, by: grouping.by, rows: folders.rows.map((g) => ({ ...g, href: DEMO || !folderSelection.has(g.group) ? undefined : folderCatalogHref(folderSelection.get(g.group)!, g.group) })), allHref: ALL_FOLDERS_HREF } : null
	);

</script>

<!-- The alerts below list every platform problem, so the banner would only repeat them. -->
<AppTopbar title="Overview" events={() => false}>
	<RefreshButton onclick={() => ((refreshedAt = performance.now()), overview.refresh())} />
</AppTopbar>

<OverviewView
	error={overview.error}
	partial={partial ? { place: `${app.location?.name ?? ''} · ${app.target?.name ?? ''}`, pages: otherPages, otherLocations: (app.bootstrap?.locations.length ?? 0) > 1 } : null}
	pending={overview.data === undefined && !overview.error}
	{to}
	now={app.now}
	name={app.location?.name ?? ''}
	{loaded}
	{issues}
	{handled}
	{healthTone}
	{latestText}
	latestHref={latest ? `/runs/${latest.id}` : null}
	{canAck}
	ackHelp={(item) => ('acknowledged' in item ? ACK_HELP.run : ACK_HELP.condition)}
	lapsedOf={(item) => conditionFor(item)?.lapsed}
	{acknowledgedLine}
	{acknowledging}
	{acknowledgeError}
	onacknowledge={acknowledge}
	metricColumns={3 + (m?.stale ? 1 : 0) + (weekCost ? 1 : 0)}
	folders={folderRows}
	{deployRows}
	changeLine={(change) => nodeChangeLine(change.nodes)}
	timeline={showTimeline ? readTimeline : null}
>
	{#snippet facts()}
		{#if m}
			<div class="health-facts">
				<!-- The out-of-date alert below already counts these. -->
				{#if m.stale?.changed && !staleListed}<span><i class="status-dot stale"></i><b>{m.stale.changed}</b> changed</span>{/if}
				{#if m.stale?.behind && !staleListed}<span><i class="status-dot behind"></i><b>{m.stale.behind}</b> behind</span>{/if}
				{#if m.checks.failing}<a class="fact-link" href={to(FAILING_CHECKS_HREF)}><i class="status-dot error"></i><b>{m.checks.failing}</b> failing {noun(m.checks.failing, 'check')}</a>{/if}
			</div>
		{/if}
	{/snippet}
	{#snippet metrics()}
		{#if m}
			<div class="metric">
				<span class="metric-label">Models</span>
				<div><strong>{m.models.total}</strong><small>deployed</small></div>
				<span class:success-note={m.models.addedThisWeek > 0}>{m.models.addedThisWeek || m.models.removedThisWeek ? `+${m.models.addedThisWeek} / −${m.models.removedThisWeek} this week` : 'No changes this week'}</span>
			</div>
			<div class="metric">
				<span class="metric-label">Runs · 24h</span>
				<div><strong>{m.runs24h.total}</strong><small>{successRate === null ? 'none finished' : `${successRate}% succeeded`}</small></div>
				<span class:warning-note={m.runs24h.failed > 0}>{m.runs24h.failed} failed · {m.runs24h.active} active</span>
			</div>
			<div class="metric">
				<span class="metric-label">Checks passing</span>
				<div><strong>{m.checks.passing}</strong><small>of {m.checks.total}</small></div>
				<span class:warning-note={m.checks.warning + m.checks.failing > 0}>{#if m.checks.failing}<a class="metric-link" href={to(FAILING_CHECKS_HREF)}>{m.checks.failing} failing</a>{:else}0 failing{/if} · {m.checks.warning} warning</span>
			</div>
			{#if m.stale}
				<div class="metric">
					<span class="metric-label">Stale</span>
					<div><strong class="stale-value">{m.stale.nodes}</strong><small>nodes</small></div>
					<span>{m.stale.changed} changed · {m.stale.behind} behind{#if m.stale.sources !== null} · {plural(m.stale.sources, 'source')} late{/if}</span>
				</div>
			{/if}
			{#if weekCost}
				<div class="metric" data-testid="cost-card">
					<span class="metric-label">Cost · 7 days{#if weekCost.usd === null}<HelpTip text={CREDIT_PRICE_HINT} label="Why credits" />{/if}</span>
					<div><strong title={costTitle(weekCost)}>{formatQueryCost(weekCost)}</strong></div>
					<span>{plural(weekCost.runs, 'run')} · <a class="metric-link" href={to('/cost')}>By job and folder</a></span>
					<!-- As on the Cost page: the demo's recording holds one day of real cost, and the days before it are samples. -->
					{#if DEMO}<p class="sample-note">Days before today are sample data</p>{/if}
				</div>
			{/if}
		{/if}
	{/snippet}
	{#snippet actions(item, view)}
		{#if item.kind === 'platform_event' && item.event.kind === 'unreadable_event_skipped' && item.event.members?.length && canDismissSkips}
			{@const storageIds = item.event.members.map(Number)}
			<Button variant="outline" size="sm" title={DISMISS_HELP} disabled={dismissing === view.key} onclick={() => dismissSkips(view.key, storageIds)} data-testid="attention-dismiss">Dismiss</Button>
		{/if}
		{#if item.kind === 'platform_event' && item.event.sync?.halted}
			{@const outcome = resumed[view.key]}
			<span class="resume" data-testid="attention-resume">
				<ActionStatus
					size="sm"
					words={resuming === view.key
						? { tone: 'running', label: 'requesting…', title: 'Sending the request' }
						: outcome?.cause
							? { tone: 'failed', label: 'couldn’t resume', title: outcome.cause }
							: outcome
								? { tone: 'running', label: requestedLabel(outcome.at, Math.max(app.now, outcome.at)), title: resumeTitle }
								: null}
					cause={resuming === view.key ? null : (outcome?.cause ?? null)}
					action={{ label: 'Resume', requires: 'connection.test', onclick: () => resume(view.key), busy: resuming === view.key, busyTitle: 'Sending the request…', title: 'Start the run-history sync again now' }}
				/>
			</span>
		{/if}
		{#if view.build}
			{@const build = view.build}
			<GatedButton requires="run.adhoc" size="sm" variant={build.variant} hint={build.tooltip ?? undefined} onclick={() => goto(to(build.href))}
				>{#if build.variant === 'stale'}<HammerIcon class="size-3.5" />{/if}<span>{build.label}{#if build.extra}<span class="label-extra">{build.extra}</span>{/if}</span></GatedButton
			>
		{/if}
	{/snippet}
</OverviewView>

<style>
	.resume {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: 4px 8px;
		max-width: 420px;
	}
</style>
