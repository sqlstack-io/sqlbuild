<script lang="ts" generics="R extends Run, N extends RunNode">
	import type { Snippet } from 'svelte';
	import CopyButton from '../copy-button.svelte';
	import InspectorSection from '../inspector-section.svelte';
	import { nodeLabel } from '../run-labels';
	import type { Run, RunNode } from '../runs';
	import { fullStamp } from '../stamps';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { groupedCount } from '@sqlstack/ui-kit/counts';
	import { formatDuration } from '@sqlstack/ui-kit/time';
	import { nodeStatusTone } from '@sqlstack/dagnet-ui/node-status';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import { errorHeadline, errorTextOf, tracebackOf } from './node-errors';
	import type { NodeCode, NodeDrawerHost, NodeDrawerView } from './node-drawer';
	import RunDrawer from './run-drawer.svelte';
	import { skipCauses } from './skips';
	import TracebackPanel from './traceback-panel.svelte';

	// A node in this run, in a drawer from the right, scoped to the run: what it did here, why it failed or
	// didn't run, what it printed and its code. The app adds its own facts and sections around these.
	let {
		host,
		view,
		node: n,
		code = null,
		width = $bindable(480),
		byline,
		links,
		alerts,
		stats,
		facts,
		checkList,
		before,
		source,
		preview,
		after
	}: {
		/** What the app adds: its links, its clock, what a run did to a node, and its output viewer. */
		host: NodeDrawerHost<N>;
		/** The run page's state, as far as this panel reads it. */
		view: NodeDrawerView<R, N>;
		/** The node's latest attempt in this run. */
		node: N;
		/** The node's own code, where it has a file: a traceback frame opens it at its line. */
		code?: NodeCode | null;
		/** Dragged from its left edge; the page keeps it while the panel is closed. */
		width?: number;
		/** The app's own facts under the name, after the node's kind: each a `span`. */
		byline?: Snippet;
		/** The app's links for the node, at the end of the facts under the name: a `span class="links"`. */
		links?: Snippet;
		/** The app's own notices under the error. */
		alerts?: Snippet;
		/** The app's own figures beside Duration: each a `div` holding a `span` and a `b`. */
		stats?: Snippet;
		/** The app's own rows after Started: each a `div` holding a `dt` and a `dd`. */
		facts?: Snippet;
		/** The app's checks of the node in this run, at the foot of In this run. */
		checkList?: Snippet;
		/** The app's own sections before Output. */
		before?: Snippet;
		/** The app's own section in place of Code, for a node whose source is not a code file. */
		source?: Snippet;
		/** The short preview of the node's code, as the app draws code. */
		preview?: Snippet<[NodeCode]>;
		/** The app's own sections after Code. */
		after?: Snippet;
	} = $props();

	const key = $derived(n.nodeKey);
	const name = $derived(nodeLabel(key));
	const cause = $derived(skipCauses(view.nodes, view.edges, [...(view.run ? [view.run] : []), ...(view.detail?.children ?? [])])(n));
	let codeEl = $state<HTMLDivElement>();
	// A traceback frame's line comes into view once the code is there.
	$effect(() => {
		const line = view.codeLine;
		if (line == null || !codeEl) return;
		codeEl.querySelector('.hit')?.scrollIntoView({ block: 'center' });
	});
	const output = $derived(view.output.filter((l) => l.nodeKey === key && l.runId === n.runId));
	const STATUS: Record<string, string> = { success: 'Built', warn: 'Built, with warnings', failed: 'Failed', skipped: 'Skipped', running: 'Building', pending: 'Waiting', not_run: 'Not run', cancelled: 'Not run (cancelled)' };
	// A failed node's error, read when the drawer shows it: a Python traceback in place, else its first line.
	$effect(() => {
		if (n.status === 'failed') void view.loadNodeError(n);
	});
	const errorText = $derived(n.status === 'failed' ? errorTextOf(n, view.nodeError(n)) : null);
	const traceback = $derived(tracebackOf(errorText));
	const errorLine = $derived(n.errorMessage ?? errorHeadline(errorText));
	const did = $derived(host.did(n));
	/** The page that shows the node's whole output; null where the app has none. */
	const viewer = $derived(host.outputHref(n.runId, key));
</script>

<RunDrawer label="{name} in this run" testid="node-drawer" onclose={() => view.openDrawer(null)} bind:width>
	{#snippet header()}
		<!-- The name alone beside ✕, cut short when long; the links go with the facts under it. -->
		<div class="name-row">
			<span class="name" title={key} data-testid="node-panel-name">{name}</span>
			<CopyButton value={name} label="Copy node name" showValue={false} />
		</div>
		<div class="meta">
			<span>{n.kind}</span>
			{@render byline?.()}
			{#if n.jobKey && view.detail?.children.length}<span><a href={host.to(`/runs/${n.runId}`)}>{n.jobKey} · {shortRunId(n.runId)}</a></span>{/if}
			{@render links?.()}
		</div>
	{/snippet}
		<InspectorSection title="In this run">
			{#if traceback}
				<!-- The exception and the last of its traceback; the output viewer has the rest. -->
				<div class="tb-wrap"><TracebackPanel detail={traceback} file={n.errorLocation?.file ?? null} output={viewer ? `${viewer}?at=error` : null} onframe={(line) => view.openCode(key, line)} /></div>
			{:else if errorLine}
				<div class="error">
					<b>{errorLine}</b>
					{#if n.errorLocation}<div class="faint mono">{n.errorLocation.file}{n.errorLocation.line != null ? `:${n.errorLocation.line}` : ''}</div>{/if}
				</div>
			{/if}
			{@render alerts?.()}
			<div class="status-top"><StatusLabel tone={nodeStatusTone[n.status]} label={STATUS[n.status] ?? n.status} /></div>
			<div class="stats">
				<div><span>Duration</span><b>{n.startedAt ? `${formatDuration(n.startedAt, n.endedAt, host.now())}${n.status === 'running' ? ' so far' : ''}` : '—'}</b></div>
				{@render stats?.()}
			</div>
			{#if cause}
				<p class="why" data-testid="node-cause">
					{cause}{#if n.skippedBecauseOf}{@const by = n.skippedBecauseOf}
						{' · '}
						<!-- raw-button: opens the node the skip names in the panel -->
						<button class="cause-link" onclick={() => view.clickNode(by.nodeKey)} title="Open {nodeLabel(by.nodeKey)}">open {nodeLabel(by.nodeKey)}</button>
					{/if}
				</p>
			{/if}
			<dl class="kv">
				{#if did}<div><dt>Did</dt><dd>{did}</dd></div>{/if}
				{#if n.startedAt}<div><dt>Started</dt><dd class="mono">{fullStamp(n.startedAt)}</dd></div>{/if}
				{@render facts?.()}

			</dl>
			{@render checkList?.()}
		</InspectorSection>

		{@render before?.()}

		{#if output.length}
			<InspectorSection title="Output">
				{#snippet meta()}
					<span>{groupedCount(output.reduce((sum, l) => sum + (l.omitted ?? 1), 0))} lines</span>
					{#if output.some((l) => l.omitted) && viewer}<a class="viewer-link" href={viewer}>Open in viewer →</a>{/if}
				{/snippet}
				<div class="output">
					{#each output.slice(-60) as l, i (i)}
						{#if l.omitted}
							<!-- The live view is capped: the rest is in the paged viewer. -->
							{#if viewer}<a class="omitted" href={viewer}>+{groupedCount(l.omitted)} lines · open in viewer →</a>{:else}<span class="omitted">+{groupedCount(l.omitted)} lines</span>{/if}
						{:else}
							<div class:err={l.stream === 'stderr'}><span class="stream">{l.stream}</span><pre>{l.text}</pre></div>
						{/if}
					{/each}
				</div>
			</InspectorSection>
		{/if}

		{@render source?.()}
		{#if code}
			<InspectorSection title="Code">
				{#if view.codeLine != null}
					<!-- Opened from a traceback frame: the whole file, at that line. -->
					<div class="code" bind:this={codeEl}>
						<div class="file mono">{code.file}</div>
						{#each code.source.split('\n') as l, i (i)}<div class="cl" class:hit={i + 1 === view.codeLine}><span class="no">{i + 1}</span><pre>{l}</pre></div>{/each}
					</div>
				{:else}
					{@render preview?.(code)}
				{/if}
			</InspectorSection>
		{/if}

		{@render after?.()}
</RunDrawer>

<style>
	.name-row {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 4px;
	}
	.meta :global(.link) {
		color: var(--primary);
	}
	.name {
		overflow: hidden;
		min-width: 0;
		font-family: var(--font-mono);
		font-size: 14px;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		margin-top: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.meta > :global(span + span)::before {
		content: '·';
		margin-right: 12px;
		color: var(--sb-text-faint);
	}
	.meta > :global(.links) {
		display: flex;
		gap: 12px;
		margin-left: auto;
	}
	.meta > :global(.links)::before {
		content: none;
	}
	.status-top {
		margin: 2px 0 8px;
	}
	.stats {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 8px;
		margin-bottom: 8px;
	}
	.stats > :global(div) {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.stats > :global(div) > :global(span) {
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.stats > :global(div) > :global(b) {
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}
	.kv {
		display: flex;
		flex-direction: column;
		gap: 3px;
		margin: 6px 0 0;
	}
	.kv > :global(div) {
		display: grid;
		grid-template-columns: 90px minmax(0, 1fr);
	}
	.kv :global(dt) {
		color: var(--sb-text-faint);
	}
	.kv :global(dd) {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.why {
		margin: 6px 0 0;
		color: var(--muted-foreground);
	}
	.cause-link {
		color: var(--primary);
	}
	.cause-link:hover {
		text-decoration: underline;
	}
	.error {
		margin-top: 6px;
		padding: 8px 10px;
		border-left: 2px solid var(--sb-error);
		background: color-mix(in srgb, var(--sb-error) 6%, transparent);
	}
	.tb-wrap {
		margin-top: 6px;
	}
	.code {
		overflow: auto;
		max-height: 360px;
		border: 1px solid var(--border-subtle);
		border-radius: var(--radius);
		font-size: 12px;
	}
	.code .file {
		position: sticky;
		top: 0;
		padding: 6px 10px;
		border-bottom: 1px solid var(--border-subtle);
		background: var(--card);
	}
	.cl {
		display: flex;
		gap: 12px;
		padding: 0 10px;
	}
	.cl .no {
		flex: none;
		width: 24px;
		color: var(--sb-text-faint);
		font-family: var(--font-mono);
		text-align: right;
	}
	.cl pre {
		margin: 0;
		font-family: var(--font-mono);
		white-space: pre-wrap;
	}
	.cl.hit {
		box-shadow: inset 2px 0 0 var(--sb-error);
		background: color-mix(in srgb, var(--sb-error) 10%, transparent);
	}
	.output {
		max-height: 260px;
		overflow: auto;
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.output div {
		display: flex;
		gap: 8px;
		padding: 1px 4px;
	}
	.output div.err {
		background: color-mix(in srgb, var(--sb-warning) 6%, transparent);
		color: color-mix(in srgb, var(--sb-warning) 70%, var(--foreground));
	}
	.output .stream {
		flex: none;
		width: 42px;
		color: var(--sb-text-faint);
	}
	.output pre {
		margin: 0;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.viewer-link {
		margin-left: auto;
		color: var(--primary);
		font-size: 12px;
	}
	.omitted {
		display: block;
		padding: 2px 4px 4px;
		color: var(--primary);
		font-family: var(--font-sans);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.mono,
	.kv :global(.mono) {
		font-family: var(--font-mono);
	}
</style>
