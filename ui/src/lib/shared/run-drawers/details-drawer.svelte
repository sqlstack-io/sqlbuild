<script lang="ts" generics="R extends Run, P extends DetailsProvenance">
	import CopyButton from '../copy-button.svelte';
	import CommandText from '../command-text.svelte';
	import InspectorSection from '../inspector-section.svelte';
	import type { Run } from '../runs';
	import VariableValues from '../variable-values.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import { runStatusLabel, runStatusTone } from '@sqlstack/dagnet-ui/run-status';
	import type { Snippet } from 'svelte';
	import { shortImage } from '../location-detail';
	import { attemptLabel } from '../run-tree/members';
	import type { DetailsDrawerHost, DetailsDrawerView, DetailsProvenance } from './details-drawer';
	import RunDrawer from './run-drawer.svelte';

	// The run's details in the right-side panel, in three short sections: what ran, where it ran, and its
	// cost and place in the queue. Mono only for what is copied (commands, IDs); copy shows on hover.
	let {
		host,
		view,
		where,
		queue
	}: {
		/** What the app adds: its links, its clock, its command grammar and its tool's name and version. */
		host: DetailsDrawerHost<P>;
		/** The run page's state, as far as this panel reads it. */
		view: DetailsDrawerView<R, P>;
		/** The app's own rows of Where, after the worker's: each a `dt` and a `dd`. */
		where?: Snippet;
		/** The app's own rows at the head of the last section: each a `dt` and a `dd`. */
		queue?: Snippet;
	} = $props();

	const d = $derived(view.detail);
	const p = $derived(d?.provenance ?? null);
	type Related = { role: string; run: R };
	const related = $derived.by((): Related[] => {
		if (!d) return [];
		return [
			...(d.parent ? [{ role: 'Job group run', run: d.parent }] : []),
			...(d.rerunOf ? [{ role: 'Rerun of', run: d.rerunOf }] : []),
			...d.reruns.map((run) => ({ role: 'Rerun', run })),
			...d.children.map((run) => ({ role: 'Job run', run }))
		];
	});
	const selection = $derived(p?.selection.length ? p.selection : (d?.selection ?? []));
	/** The settings the run applied, its job's included, in name order. */
	const settings = $derived(Object.entries(d?.run.settings ?? {}).sort(([a], [b]) => a.localeCompare(b)));
</script>

{#snippet copyable(value: string, label: string, shown: string = value)}
	<span class="copyable"><code title={value}>{shown}</code><CopyButton {value} {label} showValue={false} /></span>
{/snippet}

{#if d && view.showDetails}
	<RunDrawer label="Run details" testid="details-drawer" onclose={() => view.toggleDetails()}>
		{#snippet header()}
			<span class="title">Details</span>
			<div class="sub">Run {shortRunId(d.run.id)}{d.run.jobKey ? ` · ${d.run.jobKey}` : ''}</div>
		{/snippet}

		<InspectorSection title="What ran">
			<dl>
				{#if p?.command}<dt>Command</dt><dd><span class="copyable"><code title={p.command}><CommandText units={host.units(p.command)} /></code><CopyButton value={p.command} label="Copy command" showValue={false} /></span></dd>{/if}
				{#if selection.length}
					<dt>Selection</dt>
					<dd>
						{#if selection.length > 12}<details><summary>{selection.length} nodes</summary><code>{selection.join(' ')}</code></details>{:else}{@render copyable(selection.join(' '), 'Copy selection')}{/if}
						{#if p?.exclude.length}<span class="muted"> excluding </span><code>{p.exclude.join(' ')}</code>{/if}
					</dd>
				{/if}
				{#if settings.length}
					<dt>Settings</dt>
					<dd data-testid="run-settings">
						{#each settings as [name, value] (name)}<div><code>{name} = {typeof value === 'string' ? value : JSON.stringify(value)}</code></div>{/each}
					</dd>
				{/if}
				{#if d?.run.variables.length}
					<dt>Variables</dt>
					<dd><VariableValues variables={d.run.variables} withheld={host.withheld} testid="run-variables" /></dd>
				{/if}
				{#if p}
					<dt>Project</dt>
					<dd>Version {p.snapshotGeneration}{#if p.gitDirty}<span class="muted" title="Published with uncommitted changes"> · uncommitted changes</span>{/if}</dd>
					{#if p.gitRevision}<dt>Commit</dt><dd>{@render copyable(p.gitRevision, 'Copy commit')}</dd>{/if}
					<dt>Snapshot</dt><dd>{@render copyable(p.snapshotId, 'Copy snapshot ID')}</dd>
				{/if}
				<dt>Run ID</dt><dd>{@render copyable(d.run.id, 'Copy run ID')}</dd>
			</dl>
		</InspectorSection>

		<InspectorSection title="Where">
			<dl>
				{#if d.run.lastHeartbeatAt}<dt>Worker</dt><dd>Last heartbeat {formatAgo(d.run.lastHeartbeatAt, host.now())}</dd>{/if}
				{@render where?.()}
				{#if p}<dt>{p.imageId ? 'Image' : host.binary}</dt><dd>{#if p.imageId}{@render copyable(p.imageId, 'Copy image', shortImage(p.imageId))}<div class="muted">{host.binary} {host.version(p)}</div>{:else}{host.version(p)}{/if}</dd>{/if}
			</dl>
		</InspectorSection>

		<InspectorSection title={host.queueTitle}>
			<dl>
				{@render queue?.()}
				<dt>Priority</dt><dd>{d.run.priority}</dd>
				<dt>Rebuilds history</dt><dd title={d.run.rewriteHistory ? 'Full refresh or a set window; rerunning needs run.rewrite_history' : undefined}>{d.run.rewriteHistory ? 'Yes' : 'No'}</dd>
				<dt>Queued</dt><dd>{formatStamp(d.run.queuedAt)}</dd>
				{#if d.run.tickScheduledFor}<dt>Scheduled for</dt><dd>{formatStamp(d.run.tickScheduledFor)}</dd>{/if}
				{#if related.length}
					<dt>Related runs</dt>
					<dd>
						<ul>
							{#each related as r (`${r.role}-${r.run.id}`)}
								<li>
									<a href={host.to(`/runs/${r.run.id}`)} title="{r.role} {r.run.id} · {runStatusLabel[r.run.status]}">
										<span class="muted">{r.role}</span>
										<i style:background={runStatusTone[r.run.status]}></i>
										{shortRunId(r.run.id)}{#if r.role === 'Job run' && r.run.jobKey} · {r.run.jobKey}{/if}
										{#if r.role === 'Job run'}{@const attempt = attemptLabel(r.run, d.children)}{#if attempt}<span class="muted" data-testid="member-attempt">{attempt}</span>{/if}{/if}
									</a>
								</li>
							{/each}
						</ul>
					</dd>
				{/if}
			</dl>
		</InspectorSection>
	</RunDrawer>
{/if}

<style>
	.title {
		font-size: 14px;
		font-weight: 600;
	}
	.sub {
		margin-top: 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	dl {
		display: grid;
		grid-template-columns: 110px 1fr;
		gap: 8px 12px;
		padding: 10px 6px 12px;
	}
	dt {
		color: var(--muted-foreground);
	}
	dd {
		min-width: 0;
		margin: 0;
		overflow-wrap: anywhere;
	}
	.muted {
		color: var(--muted-foreground);
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	/* Copy shows on hover or focus, beside the value it copies. */
	.copyable {
		display: inline-flex;
		max-width: 100%;
		align-items: flex-start;
		gap: 4px;
	}
	/* Long values (a command, a selection) wrap rather than being cut off. */
	.copyable code {
		overflow-wrap: anywhere;
	}
	.copyable :global(.copy) {
		opacity: 0;
	}
	.copyable:hover :global(.copy),
	.copyable :global(.copy:focus-visible) {
		opacity: 1;
	}
	summary {
		width: fit-content;
		color: var(--primary);
		cursor: pointer;
	}
	ul {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	li a {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	li a:hover {
		color: var(--primary);
	}
	i {
		width: 7px;
		height: 7px;
		border-radius: 50%;
	}
</style>
