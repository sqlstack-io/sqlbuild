<script lang="ts">
	import DisclosureButton from '$lib/components/disclosure-button.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import Loading from '$lib/components/loading.svelte';
	import { openRow, to } from '$lib/paths';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import RadarIcon from '@lucide/svelte/icons/radar';
	import UserIcon from '@lucide/svelte/icons/user';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import DataTable from '$lib/components/list/data-table.svelte';
	import type { TableColumn } from '$lib/components/list/table-columns';
	import type { RunRow } from '$lib/api';
	import CopyButton from '$lib/components/copy-button.svelte';
	import RunStatusPill from '$lib/components/operate/run-status-pill.svelte';
	import { formatAgo, formatDuration, formatStamp } from '$lib/format/time';
	import { narrowingTag, selectionSummary, shortRunId } from '$lib/operate/labels';
	import { parseCommand, shellQuote } from '$lib/run/command';
	import { app } from '$lib/state/app.svelte';
	import { ignoresAuditFailures, runKindLabel, runStatusTone } from '$lib/status';
	import type { RunsState } from './state.svelte';
	import type { TokenKey } from './types';
	import { statusLine } from './utils';

	let { list, onfilter, emptyText }: { list: RunsState; onfilter: (key: TokenKey, value: string) => void; emptyText: string } = $props();

	const ROW_H = 52;
	const OVERSCAN = 8;
	const rows = $derived(list.display);
	let last = $state(0);
	const runColumns: TableColumn[] = [
		{ id: 'sel', label: '', width: '40px', class: 'sel' },
		{ id: 'run', label: 'Run', width: '140px' },
		{ id: 'what', label: 'What', minWidth: 200 },
		{ id: 'by', label: 'Started by', width: '220px' },
		{ id: 'status', label: 'Status', width: '280px' },
		{ id: 'started', label: 'Started', width: '150px' },
		{ id: 'took', label: 'Took', width: '90px', align: 'right' }
	];

	// Fetch the next cursor page when the window nears the end.
	$effect(() => {
		if (list.hasMore && !list.loadingMore && !list.loading && last >= rows.length - OVERSCAN) void list.loadMore();
	});

	const toneColor = { muted: 'var(--muted-foreground)', warn: 'var(--sb-warning)', error: 'var(--sb-error)', live: 'var(--sb-running)' };
	const kindToken = (r: RunRow) => (r.run.kind === 'adhoc' ? 'adhoc' : r.run.kind);
	// What an ad-hoc command ran: its selectors, else whatever followed the verb (`--changed`, `--exclude …`).
	/** An ad-hoc run's selectors in one line, or how many when they are many; the row's tooltip has the whole command. */
	const adhocWhat = (command: string[]) => {
		const select = parseCommand(command.map(shellQuote).join(' ')).select;
		return select.length ? selectionSummary(select, 'selector').text : command.slice(1).join(' ') || 'whole project';
	};
</script>

{#snippet chip(key: TokenKey, value: string, label: string, title: string)}
	<!-- raw-button: a value chip in a run row; clicking it filters the list by that value -->
	<button type="button" class="chip" onclick={() => onfilter(key, value)} {title}>{label}</button>
{/snippet}

<DataTable class="runs" columns={runColumns} rows={rows} key={(d) => d.key} rowHeight={ROW_H} windowAbove={0} onwindow={(r) => (last = r.last)} empty={emptyText}>
	{#snippet head(c)}
		{#if c.id === 'sel'}
			<input type="checkbox" class="sb-check" checked={list.allVisibleSelected} indeterminate={list.selected.size > 0 && !list.allVisibleSelected} onchange={() => list.toggleAll()} aria-label="Select all loaded runs" />
		{/if}
	{/snippet}
	{#snippet row(d)}
				{@const r = d.row.run}
				{@const line = statusLine(d.row, app.now)}
				<tr class:child={d.child} class:checked={list.selected.has(r.id)} onclick={(e) => openRow(e, `/runs/${r.id}`)} onauxclick={(e) => e.button === 1 && openRow(e, `/runs/${r.id}`)}>
					<td class="sel">
						<i class="stripe" style:background={ignoresAuditFailures(r.status, r.ignoredAuditFailures) ? 'var(--sb-warning)' : runStatusTone[r.status]}></i>
						<input type="checkbox" class="sb-check" checked={list.selected.has(r.id)} onchange={() => list.toggleSelected(r.id)} aria-label="Select run {shortRunId(r.id)}" />
					</td>
					<td>
						<div class="run-id">
							<a class="mono" href={to(`/runs/${r.id}`)} title={r.id}>{shortRunId(r.id)}</a>
							<CopyButton value={r.id} label="Copy run ID" />
							{#if r.childRunCount && !d.child && !list.params.children}
								<DisclosureButton open={list.expanded.has(r.id)} onclick={() => list.toggleExpanded(r.id)} title="{list.expanded.has(r.id) ? 'Hide' : 'Show'} the {r.childRunCount} job runs in this group" class="ml-0.5 gap-0.5 text-[11.5px]">{r.childRunCount}</DisclosureButton>
							{/if}
						</div>
						{#if d.child || (list.params.children && r.parentRunId)}
							<div class="cell-desc">in job group <a href={to(`/runs/${r.parentRunId}`)}>{shortRunId(r.parentRunId ?? '')}</a></div>
						{/if}
					</td>
					<td class="what">
						<div class="line">
							{#if r.jobKey}
								{@render chip('job', r.jobKey, r.jobKey, `Show only runs of ${r.jobKey}`)}
								{#if r.narrowing}{@const tag = narrowingTag(r.narrowing, r.jobKey)}<span class="part" title={tag.title}>{tag.text}</span>{/if}{#if r.window}<span class="part" title="Processed the cursor range {r.window.start} → {r.window.end}">window</span>{/if}
							{:else}
								{#if r.adhocJobs.length}<span class="adhoc" title="Runs {r.adhocJobs.join(', ')} as one job group{r.command ? `: sqb ${r.command.join(' ')}` : ''}">ad hoc · {r.adhocJobs.join(' + ')}</span>{:else}<span class="adhoc" title={r.command ? `sqb ${r.command.join(' ')}` : undefined}>ad hoc{#if r.command}: <code>{adhocWhat(r.command)}</code>{/if}</span>{/if}
							{/if}
							{@render chip('kind', kindToken(d.row), runKindLabel[r.kind].toLowerCase(), `Show only ${runKindLabel[r.kind].toLowerCase()} runs`)}
						</div>
					</td>
					<td class="by">
						<div class="line">
							{#if r.origin === 'schedule' && r.triggerName}
								<CalendarClockIcon size={13} />
								{@render chip('schedule', r.triggerName, r.triggerName, `Show only runs started by the ${r.triggerName} schedule`)}
								<a class="go" href={to(`/triggers/${r.triggerId}`)} title="Open the schedule">↗</a>
							{:else if r.origin === 'sensor' && r.triggerName}
								<RadarIcon size={13} />
								{@render chip('sensor', r.triggerName, r.triggerName, `Show only runs started by the ${r.triggerName} sensor`)}
								<a class="go" href={to(`/triggers/${r.triggerId}`)} title="Open the sensor">↗</a>
							{:else}
								<UserIcon size={13} />
								{@render chip('by', r.requestedBy.name, r.requestedBy.displayName, `Show only runs started by ${r.requestedBy.displayName} (${r.requestedBy.name})`)}
							{/if}
						</div>
						{#if r.rerunOfRunId}
							<div class="cell-desc">Rerun of <a href={to(`/runs/${r.rerunOfRunId}`)}>{shortRunId(r.rerunOfRunId)}</a></div>
						{:else if r.origin === 'schedule' && r.tickScheduledFor}
							<div class="cell-desc" title="Scheduled time of the tick that requested it">due {formatStamp(r.tickScheduledFor).slice(11)}</div>
						{:else if r.runKey}
							<div class="cell-desc" title="Sensor run key: one run per key">for <code>{r.runKey}</code></div>
						{/if}
					</td>
					<td>
						<RunStatusPill status={r.status} ignored={r.ignoredAuditFailures} />
						{#if r.skippedVersions.length}{@const s = r.skippedVersions.at(-1)!}<span class="skip-mark" title="v{s.generation} not used · {s.message}" data-testid="skipped-mark"><TriangleAlertIcon size={12} /></span>{/if}
						<div class="status-line" style:color={toneColor[line.tone]} title={line.title ?? line.text}>{line.text}</div>
					</td>
					<td>
						{#if r.startedAt}
							<time class="muted" title={formatStamp(r.startedAt)}>{formatAgo(r.startedAt, app.now)}</time>
						{:else}
							<time class="muted" title="Queued {formatStamp(r.queuedAt)}">queued {formatAgo(r.queuedAt, app.now)}</time>
						{/if}
					</td>
					<td class="num">
						<span class:live={!r.endedAt && !!r.startedAt} class="muted took">{r.startedAt ? formatDuration(r.startedAt, r.endedAt, app.now) : '—'}</span>
					</td>
				</tr>
	{/snippet}
	{#snippet emptyRow()}
		<tr class="load-row">
			<td colspan={runColumns.length} class="empty">
				{#if list.error}
					<span class="err">Couldn't load runs: {list.error}</span> <Button variant="link" size="inline" onclick={() => list.refresh()}>Retry</Button>
				{:else if list.resetting}
					<Loading lines={4} />
				{:else}
					{emptyText}
				{/if}
			</td>
		</tr>
	{/snippet}
	{#snippet after()}
		{#if list.loadingMore || list.hasMore}
			<tr class="load-row"><td colspan={runColumns.length} class="empty">Loading more…</td></tr>
		{:else if rows.length > 20}
			<tr class="load-row"><td colspan={runColumns.length} class="empty">That's all {rows.length} runs.</td></tr>
		{/if}
	{/snippet}
</DataTable>

<style>
	/* A group run whose jobs passed over a newer version. */
	.skip-mark {
		display: inline-flex;
		margin-left: 6px;
		vertical-align: middle;
		color: var(--sb-warning);
	}
	tr.checked td {
		background: color-mix(in srgb, var(--primary) 7%, transparent);
	}
	:global(.runs .sel) {
		position: relative;
		padding-right: 4px !important;
		padding-left: 14px !important;
		text-align: center;
	}
	.stripe {
		position: absolute;
		top: 6px;
		bottom: 6px;
		left: 0;
		width: 3px;
		border-radius: var(--radius);
	}
	.run-id {
		display: flex;
		align-items: center;
		gap: 4px;
	}
	.mono,
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.run-id a:hover,
	.cell-desc a:hover {
		color: var(--primary);
		text-decoration: underline;
	}
	tr.child td:nth-child(2) {
		padding-left: 28px;
	}
	tr.child {
		background: color-mix(in srgb, var(--sb-hover) 45%, transparent);
	}
	.line {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
	}
	.chip {
		overflow: hidden;
		max-width: 100%;
		padding: 0 7px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--foreground);
		font-size: 12px;
		line-height: 18px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.chip:hover {
		border-color: color-mix(in srgb, var(--primary) 50%, var(--border));
		background: var(--sb-hover);
	}
	.what .chip + .chip {
		flex-shrink: 0;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.part {
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.adhoc {
		overflow: hidden;
		color: var(--muted-foreground);
		text-overflow: ellipsis;
	}
	.go {
		color: var(--sb-text-faint);
		font-size: 12px;
	}
	.go:hover {
		color: var(--primary);
	}
	.status-line {
		overflow: hidden;
		margin-top: 2px;
		font-size: 12px;
		text-overflow: ellipsis;
	}
	.muted {
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.took {
		font-variant-numeric: tabular-nums;
	}
	.took.live {
		color: var(--sb-running);
	}
	.empty {
		padding: 28px;
		color: var(--muted-foreground);
		text-align: center;
	}
	.err {
		color: var(--sb-error);
	}
</style>
