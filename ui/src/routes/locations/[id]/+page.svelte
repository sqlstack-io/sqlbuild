<script lang="ts">
	import { plural } from '$lib/format/plural';
	import PageBody from '$lib/components/page-body.svelte';
	import Loading from '$lib/components/loading.svelte';
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import RelativeTime from '$lib/components/list/relative-time.svelte';
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import ConnectionTest from '$lib/components/platform/connection-test.svelte';
	import WarehouseSyncNow from '$lib/components/platform/warehouse-sync-now.svelte';
	import WarehouseList from '$lib/components/platform/warehouse-list.svelte';
	import { environmentBuild, originWords, warehouseWords } from '$lib/platform/warehouses';
	import KeyValues from '$lib/components/platform/key-values.svelte';
	import Panel from '$lib/components/platform/panel.svelte';
	import ProblemList from '$lib/components/platform/problem-list.svelte';
	import RepublishNow from '$lib/components/platform/republish-now.svelte';
	import type { LocationInstance } from '$lib/api';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { brokenDeployPolicyHelp, brokenDeployPolicyLabel, healthHelp, locationVerdict, shortImage, targetWords, verdictTone } from '$lib/platform/labels';
	import { syncNowState } from '$lib/platform/sync-now';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { openRecord } from '../utils';
	import { firstLine, summariseProcesses } from './utils';
	import LocationSecrets from './location-secrets.svelte';

	const id = $derived(page.params.id ?? '');
	const location = createResource((client) => client.getLocation(id), ['snapshot', 'warehouse_sync', 'location_health']);
	// Without recorded history, the page lists the open problems the server derives now.
	const history = $derived(app.client.supports('listPlatformEventHistory'));
	const problems = createResource(
		(client) =>
			client.supports('listPlatformEventHistory')
				? client.listPlatformEventHistory({ locationId: id })
				: client.listPlatformEvents({ activeOnly: true }).then((events) => events.filter((e) => e.locationId === id).map(openRecord)),
		['platform_events', 'warehouse_sync', 'location_health']
	);
	const detail = $derived(location.data ?? null);
	const envBuild = $derived(detail ? environmentBuild(detail.warehouses) : null);
	let problemView = $state<'open' | 'all'>('open');
	const problemRows = $derived((problems.data ?? []).filter((e) => problemView === 'all' || e.active));
	const openProblems = $derived((problems.data ?? []).filter((e) => e.active).length);
	const processes = $derived(summariseProcesses(detail?.instances ?? []));
	const running = $derived(processes.live[0] ?? null);
	// "Healthy" never sits beside a failing sync, a failed or missing connection test, or no check-in: the headline names the worst.
	const sync = createResource((client) => client.getWarehouseSync({ locationId: id }), ['warehouse_sync']);
	const headline = $derived(detail ? locationVerdict(detail.verdict) : null);

	const instanceTone: Record<LocationInstance['state'], string> = {
		live: 'var(--sb-success)',
		stale: 'var(--sb-warning)',
		gone: 'var(--sb-text-faint)'
	};
	const instanceLabel: Record<LocationInstance['state'], string> = { live: 'Running', stale: 'Not checking in', gone: 'Stopped' };
</script>

<AppTopbar title="Locations" subject={detail ? `${detail.name} · Locations` : null}>
	<RefreshButton onclick={() => (location.refresh(), problems.refresh())} />
</AppTopbar>

<div class="flex min-h-0 flex-1 flex-col">
	{#if location.error}
		<div class="text-[var(--sb-error)] px-6 py-4 text-[13px]">Couldn't load this location: {location.error}</div>
	{:else if location.data === null}
		<div class="text-muted-foreground px-6 py-4 text-[13px]"><a href={to(`/locations`)} class="back">← Locations</a> No location with ID <code>{id}</code>.</div>
	{:else if !detail}
		<div class="px-6 py-4"><Loading /></div>
	{:else}
		<header class="head">
			<div class="line title-line">
				<a href={to(`/locations`)} class="back">← Locations</a>
				<span class="font-display text-[17px] font-semibold">{detail.name}</span>
				<span class="muted">· {targetWords(detail.target)}</span>
				<span class="right">
					{#if headline}
						<span title={healthHelp[detail.health]} data-testid="location-headline"><StatusLabel tone={verdictTone[headline.tone]} label={headline.label} /></span>
					{/if}
					{#if openProblems}<a class="count" href="#problems">{plural(openProblems, 'problem')}</a>{/if}
				</span>
			</div>

			<div class="line muted">
				{#if detail.snapshot}
					<span title="Snapshot {detail.snapshot.id}, generation {detail.snapshot.generation}, deployed {formatStamp(detail.snapshot.publishedAt)}">
						<!-- A deploy not made from git has no commit or author, so each part shows only with its value. -->
						<b class="fg">Version {detail.snapshot.generation}</b>{#if detail.snapshot.gitRevision} · commit <code>{detail.snapshot.gitRevision}</code>{#if detail.snapshot.gitDirty}{' '}<span class="warn">with uncommitted changes</span>{/if}{/if}
						{#if detail.snapshot.gitAuthor}· by {detail.snapshot.gitAuthor}{/if} · deployed {formatAgo(detail.snapshot.publishedAt, app.now)} · sqb {detail.snapshot.sqbVersion}
					</span>
				{:else}
					Nothing deployed yet
				{/if}
			</div>

			<div class="line">
				<span class="muted">
					{#if processes.live.length === 1 && running}
						<b class="fg">Running</b> ·
						{#if running.imageId}image <code title={running.imageId}>{shortImage(running.imageId)}</code> ·{:else if detail.imageId === null}<span title="Runs start as local processes, not containers">local process</span> ·{/if}
						<span title={formatStamp(running.lastSeenAt)}>last check-in {formatAgo(running.lastSeenAt, app.now)}</span>
					{:else if processes.live.length > 1}
						<b class="fg" title="Usually a deploy in progress; the new one takes over once it loads">{processes.live.length} processes running</b>
					{:else if detail.releaseRefusal}
						<!-- copy-allow: consequence warning -->
						<b class="err">Refused by the server</b> · no runs can start ·
						<span data-testid="release-refusal" title={formatStamp(detail.releaseRefusal.refusedAt)}>{detail.releaseRefusal.reason} ({formatAgo(detail.releaseRefusal.refusedAt, app.now)})</span>
					{:else}
						<!-- copy-allow: consequence warning -->
						<b class="err">Not running</b> · no runs can start
					{/if}
				</span>
			</div>

			<div class="line strip" data-testid="location-actions">
				<ConnectionTest compact scope={{ locationId: detail.id }} connection={detail.warehouseConnection ?? 'warehouse'} last={detail.connectionTest} deployedAt={detail.snapshot?.publishedAt ?? null} problemsHref="#problems" ontested={() => location.refresh()} />
				<WarehouseSyncNow scope={{ locationId: detail.id }} problemsHref="#problems" blocked={detail.connectionTest?.outcome === 'failed'} />
				{#if app.client.supports('republish')}<RepublishNow scope={{ locationId: detail.id }} snapshot={detail.snapshot} ondone={() => location.refresh()} />{/if}
			</div>

			{#if processes.listed.length}
				<ul class="processes">
					{#each processes.listed as i (i.id)}
						<li class:off={i.state === 'gone'}>
							<StatusLabel tone={instanceTone[i.state]} label={instanceLabel[i.state]} muted={i.state !== 'live'} />
							<code class="muted" title={i.id}>{i.id}</code>
							{#if i.imageId && i.gitRevision}<span class="muted">image <code title={i.imageId}>{shortImage(i.imageId)}</code> · commit <code>{i.gitRevision}</code></span>{/if}
							<span class="muted">{#if i.startedAt}started <RelativeTime value={formatAgo(i.startedAt, app.now)} exact={formatStamp(i.startedAt)} /> ·{/if} last check-in <RelativeTime value={formatAgo(i.lastSeenAt, app.now)} exact={formatStamp(i.lastSeenAt)} /></span>
						</li>
					{/each}
				</ul>
			{/if}

			{#if detail.failedDeploy}
				<details class="alert">
					<summary>
						<TriangleAlertIcon size={14} />
						<span class="summary-text">
							<b>Deploy failed {formatAgo(detail.failedDeploy.attemptedAt, app.now)}</b>
							· {detail.brokenDeployPolicy === 'queue' ? 'runs held' : `on version ${detail.snapshot ? detail.snapshot.generation : 'before'}`}
							· <code>{firstLine(detail.failedDeploy.error)}</code>
						</span>
						<span class="more">View error</span>
					</summary>
					<div class="alert-body">
						<p title="A deploy takes over only once it loads cleanly">{#if detail.failedDeploy.gitRevision}Commit <code>{detail.failedDeploy.gitRevision}</code>{:else}The new version{/if}{#if detail.failedDeploy.imageId} (image <code>{shortImage(detail.failedDeploy.imageId)}</code>){/if} didn't load.</p>
						<pre>{detail.failedDeploy.error}</pre>
					</div>
				</details>
			{:else if detail.lastLoadError}
				<details class="alert">
					<summary>
						<TriangleAlertIcon size={14} />
						<span class="summary-text"><b>The last load reported an error</b> · <code>{firstLine(detail.lastLoadError)}</code></span>
						<span class="more">View error</span>
					</summary>
					<div class="alert-body"><pre>{detail.lastLoadError}</pre></div>
				</details>
			{:else if detail.health === 'falling_back'}
				<div class="alert note">
					<TriangleAlertIcon size={14} />
					<span class="summary-text">
						<b title="The location keeps the error: see its output, or run sqb compile in its project">Reload failed</b> · on version {detail.snapshot ? detail.snapshot.generation : 'before'}
					</span>
				</div>
			{/if}
			{#if detail.missingSecrets.length}<LocationSecrets missing={detail.missingSecrets} />{/if}
			{#snippet warehouses()}<WarehouseList warehouses={detail.warehouses} />{/snippet}
			{#snippet poolCaps()}
				<span class="pool-caps">
					{#each detail.poolCapWarnings as w, i (`${w.jobKey}:${w.pool}`)}
						<span title={w.message}>{i ? ' · ' : ''}{w.kind} <a href={to(`/jobs/${w.jobKey}`)}>{w.jobKey}</a> takes {w.amount} of pool {w.pool}; capped at {w.cap}, so it runs alone in that pool</span>
					{/each}
				</span>
			{/snippet}
			<details class="facts">
				<!-- Only the host running the location can show an environment variable's value, so where the build warehouse comes from shows without opening Details. -->
				<summary>Details{#if envBuild}<span class="faint" data-testid="build-warehouse-note" title="Only the host running the location can show this variable's value">&nbsp;·&nbsp;builds on <code>{warehouseWords(envBuild) ?? 'the default warehouse'}</code> from {originWords(envBuild)}</span>{/if}{#if detail.poolCapWarnings.length}<span class="faint">&nbsp;·&nbsp;{plural(detail.poolCapWarnings.length, 'pool cap note')}</span>{/if}</summary>
				<div class="facts-body">
					<KeyValues
						rows={[
							{ label: 'Location ID', value: detail.id, mono: true },
							detail.createdAt && { label: 'Created', value: formatAgo(detail.createdAt, app.now), title: formatStamp(detail.createdAt) },
							{ label: 'Target', value: [targetWords(detail.target), detail.target.connectionSummary].filter(Boolean).join(' · ') },
							detail.warehouseConnection && { label: 'Warehouse connection', value: detail.warehouseConnection, mono: true },
							detail.warehouses.length && { label: 'Warehouses', content: warehouses },
							detail.poolCapWarnings.length && { label: 'Pool caps', help: 'This server’s pool_caps lower a pool’s limit below what these jobs ask for; each takes the whole pool, so it runs alone in it.', content: poolCaps },
							detail.brokenDeployPolicy && {
								label: 'If a deploy fails',
								value: brokenDeployPolicyLabel[detail.brokenDeployPolicy === 'fallback' ? 'fallback' : 'hold'],
								help: brokenDeployPolicyHelp[detail.brokenDeployPolicy === 'fallback' ? 'fallback' : 'hold']
							}
						].filter((row) => !!row)}
					/>
				</div>
			</details>
		</header>

		<PageBody padding="24px">
			<div id="problems">
				<Panel
					title="Problems"
					help={history ? 'Overdue schedules, failed deploys, runs that couldn’t start, connection tests and warehouse syncs that failed.' : 'Late schedules, and the location no longer checking in.'}
				>
					{#snippet actions()}
						{#if history}<SegmentedFilter
							bind:value={problemView}
							options={[
								{ value: 'open', label: 'Open', count: openProblems },
								{ value: 'all', label: 'History', count: problems.data?.length ?? 0 }
							]}
						/>{/if}
					{/snippet}
					<ProblemList events={problemRows} resource={problems} currentLocationId={id} empty={problemView === 'open' ? 'No open problems.' : 'No problems recorded for this location.'} />
				</Panel>
			</div>

		</PageBody>
	{/if}
</div>

<style>
	.head {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 14px 24px 12px;
		border-bottom: 1px solid var(--border);
		font-size: 12.5px;
	}
	.line {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 8px;
	}
	/* Test connection, Sync now and Republish on a line of their own, each cause on a line of its own below; each lead's left margin spaces the groups, so the first one's is taken back. */
	.strip {
		flex-wrap: wrap;
		justify-content: flex-start;
		margin-left: -14px;
		row-gap: 4px;
		column-gap: 8px;
	}
	.note {
		font-size: 12.5px;
		font-weight: 500;
	}
	/* A narrow page wraps the title line between its parts first; the target and adapter wrap inside only when
	   longer than a row. On a phone the back link takes a row of its own, as on a trigger's or a check's page. */
	.title-line {
		flex-wrap: wrap;
		gap: 4px 10px;
	}
	.back {
		white-space: nowrap;
	}
	.right {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-left: auto;
	}
	.back {
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.back:hover {
		color: var(--foreground);
	}
	.fg {
		color: var(--foreground);
		font-weight: 500;
	}
	.processes {
		display: flex;
		flex-direction: column;
		margin: 2px 0;
		border-top: 1px solid var(--border);
	}
	.processes li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px 14px;
		padding: 5px 2px;
		border-bottom: 1px solid var(--border);
	}
	.processes li.off {
		opacity: 0.7;
	}
	/* A failed deploy or load: one line like the rest of the header, its error behind View error. */
	.alert summary {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 2px 0;
		cursor: pointer;
		list-style: none;
	}
	.alert summary::-webkit-details-marker {
		display: none;
	}
	.alert summary > :global(svg) {
		flex: 0 0 auto;
		color: var(--sb-error);
	}
	.summary-text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.summary-text b {
		font-weight: 600;
	}
	.more {
		flex: 0 0 auto;
		color: var(--primary);
		font-size: 12px;
	}
	.alert[open] .more {
		visibility: hidden;
	}
	.count {
		color: var(--muted-foreground);
	}
	.count:hover {
		color: var(--foreground);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.note {
		display: flex;
		align-items: baseline;
		gap: 8px;
		padding: 2px 0;
	}
	.note > :global(svg) {
		flex: 0 0 auto;
		align-self: center;
		color: var(--sb-warning);
	}
	.note .summary-text {
		white-space: normal;
	}
	.alert-body {
		padding: 4px 0 6px 22px;
		color: var(--muted-foreground);
	}
	.alert-body p {
		margin-bottom: 8px;
	}
	.facts summary {
		width: max-content;
		color: var(--muted-foreground);
		cursor: pointer;
	}
	.facts-body {
		max-width: 640px;
		padding: 8px 0 2px;
	}
	#problems {
		scroll-margin-top: 12px;
	}
	pre {
		overflow: auto;
		padding: 8px 10px;
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--sb-mono-err);
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.muted {
		color: var(--muted-foreground);
	}
	.warn {
		color: var(--sb-warning);
	}
	.err {
		color: var(--sb-error);
		font-weight: 500;
	}
	@media (max-width: 767px) {
		.back {
			flex-basis: 100%;
		}
	}
</style>
