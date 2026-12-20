<script lang="ts">
	import { countBy } from '@sqlstack/ui-kit/list/count-by';
	import UsersIcon from '@lucide/svelte/icons/users';
	import WorkflowIcon from '@lucide/svelte/icons/workflow';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import ChoiceFilter from '@sqlstack/ui-kit/list/choice-filter.svelte';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { changePending, shownState } from './trigger-changes.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { isActiveRun, isProblemRun, runStatusLabel, runStatusTone } from './run-status';
	import FittingItems from '@sqlstack/ui-kit/list/fitting-items.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { Trigger } from './triggers';
	import { jobPolicyText, overlapHelp, ownerChip, selectionTokens, type JobKind, type JobRow } from './jobs';

	let { jobs, triggers, to, openRow, now, canToggle, refusal, toggle }: {
		jobs: Resource<JobRow[]>;
		triggers: Resource<Trigger[]>;
		to: (path: string) => string;
		openRow: (event: MouseEvent, path: string) => void;
		now: number;
		canToggle: boolean;
		refusal: string;
		toggle: (trigger: Trigger) => void;
	} = $props();

	// Each trigger as chosen here, before the server's answer or a fresh read shows it.
	const triggerById = $derived(new Map((triggers.data ?? []).map((t) => [t.id, { ...t, state: shownState(t) }])));
	let query = $state('');
	let kind = $state<JobKind | 'all'>('all');
	type LastRun = 'problems' | 'active' | 'never';
	let lastRun = $state<LastRun[]>([]);
	const matchesLastRun = (j: (typeof all)[number], f: LastRun) =>
		f === 'problems' ? !!j.lastRun && isProblemRun(j.lastRun.status) : f === 'active' ? !!j.lastRun && isActiveRun(j.lastRun.status) : !j.lastRun;
	const all = $derived(jobs.data ?? []);
	const byKind = $derived(countBy(all, (j) => j.kind));
	const filtered = $derived(
		all.filter((j) => {
			if (kind !== 'all' && j.kind !== kind) return false;
			if (lastRun.length && !lastRun.some((f) => matchesLastRun(j, f))) return false;
			const q = query.trim().toLowerCase();
			return !q || `${j.key} ${j.description} ${j.select ?? ''}`.toLowerCase().includes(q);
		})
	);
	const scheduledCount = $derived(all.filter((j) => j.triggerIds.some((id) => triggerById.get(id)?.state === 'running')).length);
	// Columns the server doesn't report stay hidden rather than showing dashes.
	const showPolicy = $derived(all.some((j) => jobPolicyText(j) !== ''));
	const showOwner = $derived(all.some((j) => j.owner !== null));
	const showSelection = $derived(all.some((j) => j.select !== null));
	const jobColumns = $derived<TableColumn[]>([
		{ id: 'job', label: 'Job', minWidth: 200, truncate: false },
		...(showSelection ? [{ id: 'selection', label: 'Selection', width: '22%', truncate: false }] : []),
		{ id: 'nodes', label: 'Nodes', width: '80px', align: 'right' as const },
		...(showPolicy ? [{ id: 'policy', label: 'Policy', width: '150px', truncate: false, title: 'Whether scheduled requests skip while a run is active, and whether failed runs retry' }] : []),
		// Shares spare room with Job, so a schedule's name shows whole once the window has room for it.
		{ id: 'starts', label: 'Started by', minWidth: 160, truncate: false },
		...(showOwner ? [{ id: 'owner', label: 'Owner', width: '140px' }] : []),
		{ id: 'last', label: 'Last run', width: '180px' }
	]);
	const failingCount = $derived(all.filter((j) => j.lastRun && isProblemRun(j.lastRun.status)).length);
</script>


<ListToolbar
	loading={jobs.data === undefined}
	bind:query
	placeholder="Search jobs and job groups"
	total="{filtered.length} of {all.length}"
	counts={[
		{ tone: 'var(--sb-success)', count: scheduledCount, label: 'start automatically' },
		{ tone: 'var(--sb-error)', count: failingCount, label: 'failing', title: 'Last run failed or partial' }
	]}
>
	{#snippet filters()}
		<SegmentedFilter loading={jobs.data === undefined}
			bind:value={kind}
			options={[
				{ value: 'all', label: 'All', count: all.length },
				{ value: 'job', label: 'Jobs', count: byKind.get('job') ?? 0 },
				{ value: 'job_group', label: 'Job groups', count: byKind.get('job_group') ?? 0 }
			]}
		/>
		<ChoiceFilter
			multiple
			label="Last run"
			bind:values={lastRun}
			options={[
				{ value: 'problems', label: 'Failed or partial' },
				{ value: 'active', label: 'Active' },
				{ value: 'never', label: 'Never run' }
			]}
		/>
	{/snippet}
</ListToolbar>

<DataTable columns={jobColumns} rows={filtered} key={(j) => j.key} resource={jobs} empty={all.length ? 'No jobs match the filter.' : 'No jobs yet.'}>
	{#snippet row(j)}
				{@const jobTriggers = j.triggerIds.map((id) => triggerById.get(id)).filter((t) => t !== undefined)}
				<tr onclick={(e) => openRow(e, `/jobs/${j.key}`)}>
					<td>
						<div class="cell-name">
							{#if j.kind === 'job_group'}<LayersIcon size={15} strokeWidth={1.75} />{:else}<WorkflowIcon size={15} strokeWidth={1.75} />{/if}
							<div class="job-name min-w-0">
								<a class="one-line" href={to(`/jobs/${j.key}`)} title={j.key}>{j.key}</a>
								<div class="cell-desc" title={j.description}>{j.description}</div>
							</div>
						</div>
					</td>
					{#if showSelection}
						<td>
							{#if j.kind === 'job_group'}
								<span class="muted">—</span>
							{:else}
								<FittingItems items={selectionTokens(j.select)} label="selectors">
									{#snippet item(tok)}<span class="sb-tag pill" title={tok.token}>{#if tok.prefix}<span class="pfx">{tok.prefix}</span>{/if}{tok.name}</span>{/snippet}
								</FittingItems>
							{/if}
						</td>
					{/if}
					<td class="num muted nowrap">{j.nodeCount}</td>
					{#if showPolicy}<td class="muted" title={[j.overlap ? `overlap = ${j.overlap}: ${overlapHelp[j.overlap]}` : '', j.onFailure ? `[retry] attempts = ${j.onFailure.retries + 1}, delay_seconds = ${j.onFailure.retryDelaySeconds}` : ''].filter(Boolean).join('\n') || undefined}>{jobPolicyText(j) || '—'}</td>{/if}
					<td>
						{#if jobTriggers.length === 0}
							<span class="muted nowrap" title="No schedule or sensor starts it; start it from its page">Manual</span>
						{:else}
							<FittingItems items={jobTriggers} label="schedules and sensors">
								{#snippet item(t)}
									<span class="trigger">
										<span title={canToggle ? (t.state === 'running' ? `Pause ${t.name}: it stops starting runs` : `Turn ${t.name} on`) : refusal}>
											<button
												class="sb-toggle"
												class:on={t.state === 'running'}
												disabled={!canToggle}
												aria-busy={changePending(t.id)}
												onclick={(e) => {
													e.stopPropagation();
													toggle(t);
												}}
												aria-label="{t.state === 'running' ? 'Pause' : 'Turn on'} {t.name}"
											></button>
										</span>
										<a class:muted={t.state === 'paused'} class="one-line" href={to(`/triggers/${t.id}`)} title="{t.name} · {t.cadence}">{t.name}</a>
									</span>
								{/snippet}
							</FittingItems>
						{/if}
					</td>
					{#if showOwner}
						{@const owner = ownerChip(j.owner)}
						<td>
							{#if owner?.kind === 'team'}
								<span class="team" title="Team {owner.full}"><UsersIcon size={13} aria-hidden="true" />{owner.name}</span>
							{:else if owner}
								<span class="person" title={owner.full}><span class="initials" style:background={owner.colour} aria-hidden="true">{owner.initials}</span>{owner.name}</span>
							{:else}
								<span class="muted">—</span>
							{/if}
						</td>
					{/if}
					<td>
						{#if j.lastRun}
							<a class="last-run" href={to(`/runs/${j.lastRun.id}`)}>
								<StatusLabel tone={runStatusTone[j.lastRun.status]} label={runStatusLabel[j.lastRun.status]} />
								{#if j.lastRun.startedAt}<RelativeTime value={formatAgo(j.lastRun.startedAt, now)} exact={formatStamp(j.lastRun.startedAt)} />{/if}
							</a>
						{:else}
							<span class="muted nowrap">Never run</span>
						{/if}
					</td>
				</tr>
	{/snippet}
</DataTable>

<style>
	/* Descriptions don't wrap, so without a width limit one long description widens the whole column
	   and pushes the rest of the table off-screen. */
	.job-name {
		max-width: 420px;
	}
	.trigger {
		display: inline-flex;
		min-width: 0;
		align-items: center;
		gap: 10px;
		margin-right: 8px;
	}
	/* The shared tag, in mono, with the name standing out from its dimmed `tag:` prefix. */
	.pill {
		max-width: 100%;
		overflow: hidden;
		gap: 0;
		color: var(--foreground);
		font-family: var(--font-mono);
		text-overflow: ellipsis;
	}
	.pill .pfx {
		color: var(--sb-text-faint);
	}
	.team {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
		white-space: nowrap;
	}
	.person {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		white-space: nowrap;
	}
	.initials {
		display: inline-grid;
		width: 20px;
		height: 20px;
		flex: 0 0 20px;
		place-items: center;
		border-radius: 50%;
		color: #0d0f12;
		font-size: 10px;
		font-weight: 600;
	}
	.one-line {
		display: block;
		overflow: hidden;
		max-width: 360px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.nowrap {
		white-space: nowrap;
	}
	.last-run {
		display: inline-flex;
		align-items: center;
		gap: 10px;
	}
</style>
