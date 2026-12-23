<script lang="ts" generics="J extends JobFacts, R extends Run">
	// A job's or job group's page below the top bar: what starts it, its graph beside its facts, its runs and its
	// declaration. The host draws the graph and the selection over it, and gives the words only the product knows.
	import { untrack, type Snippet } from 'svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import DiscoveredFacts from '@sqlstack/dagnet-ui/discovered-facts.svelte';
	import { itemOf, type DiscoveredSet } from '@sqlstack/dagnet-ui/discovered';
	import { shortName } from '@sqlstack/dagnet-ui/discovered-labels';
	import { onFailureText, overlapHelp, overlapPlain } from '@sqlstack/dagnet-ui/jobs';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import { runStatusLabel, runStatusTone } from '@sqlstack/dagnet-ui/run-status';
	import { TriggerChanges, changePending, readsReplaceChoices, shownState } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
	import type { Trigger } from '@sqlstack/dagnet-ui/triggers';
	import BreakableName from '@sqlstack/ui-kit/breakable-name.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	import KeyValues from '@sqlstack/ui-kit/key-values.svelte';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import PageTabs from '@sqlstack/ui-kit/list/page-tabs.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import { formatAgo, formatDuration, formatIn, formatMs, formatStamp } from '@sqlstack/ui-kit/time';
	import Toast from '@sqlstack/ui-kit/toast.svelte';
	import InspectorHead from './inspector-head.svelte';
	import InspectorSection from './inspector-section.svelte';
	import { finishedRuns, typicalDuration, type JobFacts, type JobHost, type PickedNode, type SelectedMember } from './job-detail';
	import OutcomeStrip from './outcome-strip.svelte';
	import PathTail from './path-tail.svelte';
	import { formatNodeCounts, runOriginLabel } from './run-labels';
	import type { Run } from './runs';
	import VariableValues from './variable-values.svelte';

	let { name, job, runs, triggers, sets, now, locationName, canToggle, canSkip, refusal, startOn = 'overview', railOpen, member, picked, graphReady, graphError, host, selectionBar, graph, chips, history, code }: {
		name: string;
		/** `null` once the server says there is no such job. */
		job: Resource<J | null>;
		/** The job's recent runs, newest first. */
		runs: Resource<R[]>;
		triggers: Resource<Trigger[]>;
		/** The discovered sets with steps in this job. */
		sets: DiscoveredSet[];
		now: number;
		locationName: string | undefined;
		/** Whether the person may pause and turn on schedules and sensors, and what to say when not. */
		canToggle: boolean;
		refusal: string;
		/** Whether the person may skip a sensor's missed events when turning it on. */
		canSkip: boolean;
		/** The tab the page opens on. */
		startOn?: 'overview' | 'history';
		/** Whether the side panel shows; a group's stays closed until something is selected. */
		railOpen: boolean;
		/** The member job selected on a group's graph. */
		member: SelectedMember | null;
		/** The nodes picked on the graph. */
		picked: PickedNode[];
		/** Whether the host has what its graph draws, and why not when loading it failed. */
		graphReady: boolean;
		graphError: string | null;
		host: JobHost<J>;
		/** What narrows the graph, above it. */
		selectionBar: Snippet;
		graph: Snippet;
		/** A saved selection, read only: what the job selects and leaves out. */
		chips: Snippet<[string, string]>;
		/** A group's members by its last runs. */
		history: Snippet<[string[]]>;
		code: Snippet<[NonNullable<J['declaration']>]>;
	} = $props();

	const def = $derived(job.data ?? null);
	const rows = $derived(runs.data ?? []);
	// As chosen here, before the server's answer or a fresh read shows it.
	const jobTriggers = $derived((triggers.data ?? []).filter((t) => def?.triggerIds.includes(t.id)).map((t) => ({ ...t, state: shownState(t) })));
	readsReplaceChoices({ get loading() { return triggers.loading; }, get error() { return triggers.error; } }, () => triggers.data ?? []);
	// Turning on a paused sensor with missed events asks what to do with them first.
	const changes = new TriggerChanges(() => triggers.refresh());
	// A group's History tab: its members by its last runs.
	let tab = $state<'overview' | 'runs' | 'code' | 'history'>(untrack(() => startOn));
	const latest = $derived(rows[0] ?? null);
	// Recent finished runs, oldest first, for the side panel's strip and typical duration.
	const finished = $derived(finishedRuns(rows));
	const succeeded = $derived(finished.filter((r) => r.status === 'success').length);
	const typicalMs = $derived(typicalDuration(finished));
	// Each pool the job takes, as published.
	const pools = $derived(def?.pools ?? []);
	const notes = $derived(def ? (host.settingNotes?.(def) ?? []) : []);
	const hasSettings = $derived(!!def && (!!def.onFailure || notes.length > 0 || !!def.targets || !!(def.settings && Object.keys(def.settings).length) || def.variables.length > 0));
	const runColumns = $derived<TableColumn[]>([
		{ id: 'status', label: 'Status', width: '140px' },
		{ id: 'run', label: 'Run', width: '150px' },
		{ id: 'by', label: 'Started by', minWidth: 140 },
		{ id: 'nodes', label: 'Nodes', width: '22%' },
		{ id: 'took', label: 'Took', width: '90px' },
		{ id: 'started', label: 'Started', width: '120px' },
		{ id: 'who', label: 'Who', width: '140px' }
	]);
</script>

{#if changes.choosing}
	<!-- Loaded when a sensor asks, so the page doesn't carry the dialog's code. -->
	{#await import('@sqlstack/dagnet-ui/resume-dialog.svelte') then { default: ResumeDialog }}
	<ResumeDialog
		open
		{now}
		sensors={changes.choosing.sensors}
		{canSkip}
		action={changes.choosing.action}
		busy={changes.busy}
		error={changes.choiceError}
		onconfirm={(choice) => changes.resume(choice)}
		onclose={() => changes.close()}
	/>
	{:catch e}
		<p class="px-4 py-2 text-sm text-destructive" role="alert">Couldn't open the question about missed events: {e instanceof Error ? e.message : e}. Reload the page.</p>
	{/await}
{/if}


<div class="flex min-h-0 flex-1 flex-col">
	<div class="head">
		<a href={host.to(`/jobs`)} class="back">← Jobs</a>
		<span class="font-display text-[17px] font-semibold">{name}</span>
		{#if def}
			<span class="chip">{def.kind === 'job_group' ? `Group${def.members ? ` · ${def.members.length} jobs` : ''}` : 'Job'} · {def.nodeCount} nodes</span>
			{#each jobTriggers as t (t.id)}
				<span class="chip" class:off={t.state === 'paused'}>
					<a href={host.to(`/triggers/${t.id}`)} title={t.name}>{t.cadence}</a>
					<span title={canToggle ? (t.state === 'running' ? 'Pause' : 'Turn on') : refusal}>
						<button class="sb-toggle small" class:on={t.state === 'running'} disabled={!canToggle} aria-busy={changePending(t.id)} onclick={() => host.toggle(changes, t)} aria-label="{t.state === 'running' ? 'Pause' : 'Turn on'} {t.name}"></button>
					</span>
				</span>
			{/each}
			{#if latest}
				<a class="chip" href={host.to(`/runs/${latest.id}`)} title={formatStamp(latest.queuedAt)}>
					<i class="dot" style:background={runStatusTone[latest.status]}></i>Latest run: {runStatusLabel[latest.status]} · {formatAgo(latest.startedAt ?? latest.queuedAt, now)}
				</a>
			{/if}
		{/if}
	</div>
	{#if job.error}
		<div class="msg err">Couldn't load this job: {job.error}</div>
	{:else if job.data === null}
		<div class="msg">No job or job group <code>{name}</code> in {locationName}.</div>
	{/if}
	<Toast message={changes.error && `Nothing changed: ${changes.error}`} onclose={() => (changes.error = null)} />

	{#if def}
		<PageTabs bind:value={tab} tabs={[{ value: 'overview', label: 'Overview' }, ...(def.kind === 'job_group' ? [{ value: 'history' as const, label: 'History' }] : []), { value: 'runs', label: 'Runs', count: rows.length || undefined }, ...(def.declaration ? [{ value: 'code' as const, label: 'Code' }] : [])]} />

		{#if tab === 'overview'}
			{#if def.kind === 'job' || def.groupMembers?.length}{@render selectionBar()}{/if}
			<div class="split flex min-h-0 flex-1">
				<div class="canvas">
					{#if def.kind === 'job_group' && !def.groupMembers?.length}
						<p class="faint graph-wait">{def.groupMembers ? 'This job group has no member jobs.' : "The server doesn't report this job group's member jobs."}</p>
					{:else if !graphReady && def.kind === 'job_group'}
						<!-- Members are drawn once the jobs list says where each is declared, so the graph opens by folder rather than redrawing. -->
						<div class="graph-wait">{#if graphError}<p class="msg err">Couldn't load the member jobs: {graphError}</p>{:else}<Loading />{/if}</div>
					{:else if !graphReady}
						{#if graphError}<p class="faint graph-wait">{graphError}</p>{:else}<div class="graph-wait"><Loading /></div>{/if}
					{:else}
						{@render graph()}
					{/if}
				</div>

				{#if railOpen}
				<aside class="rail sb-scroll" class:sections={!picked.length}>
					{#if member}
						<InspectorHead title={member.key} href={host.to(`/jobs/${member.key}`)} linkLabel="Open job ↗" linkTitle="Open the page of {member.key}">
							{#snippet meta()}
								<span>Job in {name}</span>
								{#if member.nodeCount !== null && member.nodeCount !== undefined}<span>{plural(member.nodeCount, 'node')}</span>{/if}
							{/snippet}
						</InspectorHead>
						<InspectorSection title="Description">
							{#if member.description}<p class="about-text">{member.description}</p>{:else}<p class="faint">No description.</p>{/if}
						</InspectorSection>
						<InspectorSection title="Waits for">
							{#if member.waits.length}
								{#each member.waits as w (w.upstream)}
									<div class="wait" class:implied={w.through !== undefined}>
										{#if w.through !== undefined}<span class="faint">Also after</span>{/if}
										<a class="mono" href={host.to(`/jobs/${w.upstream}`)}>{w.upstream}</a>
										{#if w.through !== undefined}
											{#if w.through}<span class="faint">(through <a class="mono" href={host.to(`/jobs/${w.through}`)}>{w.through}</a>)</span>{/if}
										{:else if w.reasons.length}
											<ul class="reasons">
												{#each w.reasons as r (`${r.from}>${r.to}`)}
													<li><a class="mono" href={host.nodeHref(r.to)} title={r.to}>{shortName(r.to)}</a> reads <a class="mono" href={host.nodeHref(r.from)} title={r.from}>{shortName(r.from)}</a></li>
												{/each}
												{#if w.more}<li class="faint">+{w.more} more</li>{/if}
											</ul>
										{:else}
											<p class="faint">Runs after it; no lineage between their nodes explains the wait.</p>
										{/if}
									</div>
								{/each}
							{:else}
								<p class="faint">Doesn't wait for another job in this group.</p>
							{/if}
							{#if member.notBefore !== null}
								<p class="start-by" data-testid="member-not-before">Doesn't start before {member.notBefore.time} {member.notBefore.timezone} in runs a schedule or sensor starts.</p>
							{/if}
							{#if member.startBy !== null}
								<p class="start-by">Starts by {member.startBy.time} {member.startBy.timezone} in runs a schedule or sensor starts, even if these jobs are still running.</p>
							{/if}
						</InspectorSection>
						{#if member.notWaited.length}
							<InspectorSection title="Not waited for">
								<p class="faint">Reads their last output; they never hold it back.</p>
								{#each member.notWaited as w (w.upstream)}
									<div class="wait" data-testid="member-not-waited">
										<a class="mono" href={host.to(`/jobs/${w.upstream}`)}>{w.upstream}</a>
										{#if w.reasons.length}
											<ul class="reasons">
												{#each w.reasons as r (`${r.from}>${r.to}`)}
													<li><a class="mono" href={host.nodeHref(r.to)} title={r.to}>{shortName(r.to)}</a> reads <a class="mono" href={host.nodeHref(r.from)} title={r.from}>{shortName(r.from)}</a></li>
												{/each}
											</ul>
										{/if}
									</div>
								{/each}
							</InspectorSection>
						{/if}
						<InspectorSection title="Last run">
							{#if member.lastRun}
								{@const r = member.lastRun}
								<dl>
									<div><dt>Status</dt><dd><a href={host.to(`/runs/${r.id}`)}><i class="dot" style:background={runStatusTone[r.status]}></i>{runStatusLabel[r.status]}{r.startedAt ? ` · ${formatAgo(r.startedAt, now)}` : ''}</a></dd></div>
								</dl>
							{:else}
								<p class="faint">No runs yet.</p>
							{/if}
						</InspectorSection>
					{:else if picked.length === 1}
						{@const n = picked[0]}
						{@const found = itemOf(sets, n.key)}
						<p class="label">{n.kind}</p>
						<h2 class="mono wrap-name"><BreakableName text={n.key} /></h2>
						<a class="open" href={host.nodeHref(n.key)}>{host.openNode}</a>
						{#if n.description}<p class="desc">{n.description}</p>{/if}
						<dl>
							{#each n.facts as f (f.label)}
								<div><dt>{f.label}</dt>{#if f.path}<dd class="path"><PathTail path={f.value} /></dd>{:else}<dd class:mono={f.mono}>{#if f.tone}<i class="dot" style:background={f.tone}></i>{/if}{f.value}{f.at ? ` · ${formatAgo(f.at, now)}` : ''}</dd>{/if}</div>
							{/each}
						</dl>
						{#if found}
							<p class="label sub">Item</p>
							<dl>
								<div><dt>Step</dt><dd class="mono">{found.item.step}</dd></div>
								<div><dt>Asset</dt><dd class="mono"><BreakableName text={found.item.asset} /></dd></div>
								{#each Object.entries(found.item.args).filter(([k]) => k !== 'step') as [k, v] (k)}<div><dt class="mono">{k}</dt><dd class="mono">{v}</dd></div>{/each}
							</dl>
							<p class="label sub">Discovered set</p>
							<DiscoveredFacts {now} set={found.set} />
						{/if}
					{:else if picked.length > 1}
						<h2>{picked.length} nodes selected</h2>
						<ul class="picked">
							{#each picked as n (n.key)}<li><a href={host.nodeHref(n.key)} class="mono">{n.key}</a></li>{/each}
						</ul>
					{:else}
						{#each sets as set (set.name)}<InspectorSection title="Discovered set"><DiscoveredFacts {now} {set} /></InspectorSection>{/each}
						{#if def.description}<InspectorSection title="Description"><p class="about-text">{def.description}</p></InspectorSection>{/if}
						<InspectorSection title="Recent runs">
							{#snippet meta()}{#if rows.length}<Button variant="link" size="inline" class="text-[12px]" onclick={() => (tab = 'runs')}>All runs →</Button>{/if}{/snippet}
							{#if finished.length}
								<OutcomeStrip outcomes={finished.map((r) => r.status)} tones={runStatusTone} caption="Last {finished.length} runs" />
								<dl class="spaced">
									<div><dt>Succeeded</dt><dd>{succeeded} of {finished.length}</dd></div>
									{#if typicalMs !== null}<div><dt>Typically takes</dt><dd>{formatMs(typicalMs)}</dd></div>{/if}
									{#if latest}<div><dt>Latest</dt><dd><a href={host.to(`/runs/${latest.id}`)}><i class="dot" style:background={runStatusTone[latest.status]}></i>{runStatusLabel[latest.status]} · {formatAgo(latest.startedAt ?? latest.queuedAt, now)}</a></dd></div>{/if}
								</dl>
							{:else if runs.data === undefined && !runs.error}
								<Loading lines={2} />
							{:else}
								<p class="faint">No finished runs yet.</p>
							{/if}
						</InspectorSection>
						<InspectorSection title="Starts">
							{#if jobTriggers.length}
								<dl>
									{#each jobTriggers as t (t.id)}
										<div>
											<dt><a href={host.to(`/triggers/${t.id}`)}>{t.name}</a></dt>
											<dd class:faint={t.state === 'paused'}>{t.state === 'paused' ? 'Paused' : t.nextDueAt ? `Next ${formatIn(t.nextDueAt, now)}` : t.cadence}</dd>
										</div>
									{/each}
								</dl>
							{:else if def.memberOf?.length}
								<p class="faint">Manually, or with {#each def.memberOf as g, i (g)}{i ? ', ' : ''}<a href={host.to(`/jobs/${g}`)}>{g}</a>{/each}</p>
							{:else}
								<p class="faint">Manual only</p>
							{/if}
						</InspectorSection>
						<InspectorSection title="Definition">
							{#if def.select || def.exclude.length}<p class="label">Selection</p><div class="chips">{@render chips(def.select ?? '', def.exclude.join(' '))}</div>{/if}
							<dl>
								{#if def.owner}<div><dt>Owner</dt><dd>{def.owner}</dd></div>{/if}
								{#if def.sourceFile}<div><dt>Defined in</dt><dd class="path"><PathTail path={def.sourceFile} /></dd></div>{/if}
								{#if def.memberOf?.length}
									<div><dt>In job groups</dt><dd>{#each def.memberOf as g, i (g)}{i ? ', ' : ''}<a href={host.to(`/jobs/${g}`)}>{g}</a>{/each}</dd></div>
								{/if}
							</dl>
						</InspectorSection>
						<!-- Concurrency as facts, each explained in a help tip: nodes at once, shared tables, overlap and pools. -->
						<InspectorSection title="Concurrency">
							{#snippet meta()}<HelpTip text={host.concurrency.help} docs={host.concurrency.docs} label="How concurrency works" />{/snippet}
							{@const resolved = def.resolvedConcurrency}
							<div class="concurrency">
								{#snippet poolList()}
									<ul class="pools">
										{#each pools as use (use.pool)}
											{@const text = host.poolText(use)}
											<li class="pool" class:clamped={text.clamped}>
												<span
													>{#if text.clamped}<TriangleAlertIcon size={12} class="inline-icon" />{/if}{text.text}{#if text.detail}&nbsp;<span class:muted={!text.clamped}>({text.detail})</span>{/if}{#if text.shared.length}, shared with {#each text.shared as other, i (other)}{i ? ', ' : ''}<a href={host.to(`/jobs/${other}`)}>{other}</a>{/each}{#if text.more}&nbsp;+{text.more} more{/if}{/if}</span
												>
											</li>
										{/each}
									</ul>
								{/snippet}
								<KeyValues
									rows={[
										...(resolved ? [{ label: 'Nodes at once', value: String(resolved.limit), help: host.concurrencyHelp(def.kind) }] : []),
										host.exclusive,
										...(def.overlap ? [{ label: 'When already running', value: overlapPlain[def.overlap], title: `${overlapHelp[def.overlap]} (overlap = ${def.overlap})` }] : []),
										pools.length ? { label: 'Pools', content: poolList } : { label: 'Pools', value: 'None' }
									]}
								/>
							</div>
						</InspectorSection>
						{#if hasSettings}
							<InspectorSection title="Settings">
								<dl>
									{#if def.onFailure}<div><dt>Retries</dt><dd title="[retry] attempts = {def.onFailure.retries + 1}, delay_seconds = {def.onFailure.retryDelaySeconds}{def.memberOf?.length ? '. Inside a group run, the group retries this job while the jobs that depend on it wait' : ''}">{onFailureText(def.onFailure)}</dd></div>{/if}
									{#if def.targets}<div><dt>Targets</dt><dd>{def.targets.join(', ')}</dd></div>{/if}
								</dl>
								{#each notes as note (note.testid)}<p class="note" data-testid={note.testid} title={note.title}>{note.text}</p>{/each}
								{#if def.settings && Object.keys(def.settings).length}
									<p class="label">Options</p>
									{#each Object.entries(def.settings) as [flag, value] (flag)}
										<p class="setting"><code>{flag}{value === true ? '' : ` ${value}`}</code></p>
									{/each}
								{/if}
								{#if def.variables.length}
									<p class="label">Variables</p>
									<VariableValues withheld={host.withheld} variables={def.variables} testid="job-variables" />
								{/if}
							</InspectorSection>
						{/if}
					{/if}
				</aside>
				{/if}
			</div>
		{:else if tab === 'history'}
			{@render history(def.members ?? [])}
		{:else if tab === 'runs'}
			<DataTable columns={runColumns} rows={rows} key={(r) => r.id} resource={runs} empty="No runs yet.">
				{#snippet row(r)}
					<tr onclick={(e) => host.openRow(e, `/runs/${r.id}`)}>
						<td><i class="dot" style:background={runStatusTone[r.status]}></i>{runStatusLabel[r.status]}</td>
						<td><a href={host.to(`/runs/${r.id}`)} class="mono" title={r.id}>{shortRunId(r.id)}</a>{#if r.narrowing}{@const tag = host.narrowingTag(r.narrowing, r.jobKey)}<span class="part" title={tag.title}>{tag.text}</span>{/if}</td>
						<td class="faint">{runOriginLabel[r.origin]}{r.parentRunId ? ` in job group run ${shortRunId(r.parentRunId)}` : r.triggerName ? ` · ${r.triggerName}` : ''}</td>
						<td class="faint">{formatNodeCounts(r.nodeCounts)}</td>
						<td class="faint">{r.startedAt ? formatDuration(r.startedAt, r.endedAt, now) : '—'}</td>
						<td class="faint" title={formatStamp(r.queuedAt)}>{formatAgo(r.startedAt ?? r.queuedAt, now)}</td>
						<td class="faint" title={r.requestedBy.name}>{r.requestedBy.displayName}</td>
					</tr>
				{/snippet}
			</DataTable>
		{:else if def.declaration}
			<PageBody padding="12px 24px">
				{@render code(def.declaration)}
			</PageBody>
		{/if}
	{/if}
</div>

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px 10px;
		padding: 10px 24px;
		font-size: 12.5px;
	}
	.back {
		margin-right: 2px;
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 24px;
		padding: 0 8px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--card);
		color: var(--muted-foreground);
		font-size: 12px;
		white-space: nowrap;
	}
	a.chip:hover,
	.chip a:hover {
		color: var(--primary);
	}
	.chip.off {
		opacity: 0.7;
	}
	.part {
		margin-left: 8px;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	i.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 6px;
		border-radius: 50%;
	}
	.chip i {
		margin-right: 0;
	}
	.faint {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.msg {
		padding: 14px 24px;
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.err {
		color: var(--sb-error);
	}
	.canvas {
		position: relative;
		min-width: 0;
		flex: 1;
	}
	.graph-wait {
		height: 100%;
		padding: 14px 24px;
		background: var(--sb-inset);
	}
	.rail {
		width: 320px;
		flex-shrink: 0;
		overflow: auto;
		padding: 16px 18px;
		border-left: 1px solid var(--border);
		font-size: 12.5px;
	}
	.rail h2 {
		margin-bottom: 4px;
		font-size: 13.5px;
		font-weight: 600;
		word-break: break-all;
	}
	/* Names wrap between their words, as BreakableName breaks them, not at every character. */
	.rail h2.wrap-name {
		word-break: normal;
		overflow-wrap: normal;
	}
	dd.path {
		flex: 1;
		min-width: 0;
	}
	.label.sub {
		margin: 14px 0 4px;
		padding-top: 10px;
		border-top: 1px solid var(--border);
	}
	.rail.sections {
		padding: 0;
	}
	.about-text {
		color: var(--muted-foreground);
		font-size: 13px;
		line-height: 1.5;
	}
	.wait + .wait,
	.start-by {
		margin-top: 10px;
	}
	.wait.implied + .wait.implied {
		margin-top: 3px;
	}
	.reasons {
		margin-top: 4px;
		padding-left: 12px;
		border-left: 1px solid var(--border);
	}
	.reasons li {
		padding: 1px 0;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.spaced {
		margin-top: 12px;
	}
	.chips {
		margin: 3px 0 10px;
	}

	.label {
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.open {
		display: inline-block;
		margin-bottom: 10px;
		color: var(--primary);
		font-size: 12px;
	}
	.desc {
		margin-bottom: 12px;
		line-height: 1.5;
	}
	dl div {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 3px 0;
	}
	dt {
		flex-shrink: 0;
		color: var(--muted-foreground);
	}
	dd {
		min-width: 0;
		overflow-wrap: anywhere;
		text-align: right;
	}
	.picked li {
		padding: 2px 0;
	}
	/* The Concurrency panel: key-value facts; pools list one per line, any detail quieter beside it. */
	.concurrency :global(dd) {
		white-space: normal;
	}
	.pools {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
		line-height: 1.4;
	}
	.pools .muted {
		color: var(--muted-foreground);
	}
	.pools .pool {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	/* A pool this server caps below what the job asks: it takes the whole pool, so it runs alone there. */
	.pools .pool.clamped {
		padding: 4px 8px;
		border-left: 3px solid var(--sb-warning);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--sb-warning) 10%, transparent);
		color: var(--sb-warning);
	}
	.pools .pool.clamped a {
		color: inherit;
		text-decoration: underline;
	}
	.pools :global(.inline-icon) {
		display: inline;
		margin-right: 4px;
		vertical-align: -1px;
	}
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.setting {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 8px;
		padding: 2px 0;
		font-size: 12px;
	}
	a:hover {
		color: var(--primary);
	}
	.note {
		margin: 6px 0 0;
		color: color-mix(in srgb, var(--sb-warning) 70%, var(--foreground));
		font-size: 12px;
	}
	/* Below 1024px the sidebar and the details leave the graph too little room beside each other: the graph
	   keeps a fixed height and the details follow it in one scroll. */
	@media (max-width: 1023px) {
		.split {
			flex-direction: column;
			overflow-y: auto;
		}
		/* At least 60% of the screen, and all of it when a job group's details are closed. */
		.canvas {
			height: 60vh;
			min-height: 320px;
			flex: 1 0 auto;
		}
		.rail {
			width: auto;
			overflow: visible;
			border-top: 1px solid var(--border);
			border-left: 0;
		}
	}
</style>
