<script lang="ts" generics="L extends LocationFacts, P extends { active: boolean }">
	// A location's page below the top bar: what is deployed, the processes running it, a failed deploy or load,
	// and its problems. The host adds its target's words, its actions and what else it knows of the location.
	import type { Snippet } from 'svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { plural } from '@sqlstack/ui-kit/counts';
	import KeyValues from '@sqlstack/ui-kit/key-values.svelte';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import Panel from '@sqlstack/ui-kit/panel.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { firstLine, shortImage, summariseProcesses, type LocationFacts, type LocationProcess } from './location-detail';

	type FactRow = { label: string; value?: string; title?: string; help?: string; tone?: string; mono?: boolean; content?: Snippet };

	let { id, location, problems, history, now, to, verdictOf, targetLabel, targetDetail, deployedWith, reloadHelp, problemsHelp, extraFacts, actions, alerts, detailsNote, problemList }: {
		id: string;
		/** `null` once the server says there is no such location. */
		location: Resource<L | null>;
		problems: Resource<P[]>;
		/** The server records past problems, so the panel offers them beside the open ones. */
		history: boolean;
		now: number;
		to: (path: string) => string;
		/** The location's health in words, its colour, and what that health means. */
		verdictOf: (location: L) => { color: string; label: string; help: string };
		/** The target beside the name, such as its name and what it builds on. */
		targetLabel: (location: L) => string;
		/** The target's row under Details. */
		targetDetail: (location: L) => string;
		/** What published the deployed version, such as the command and its version. */
		deployedWith: (location: L) => string;
		/** Where to read the error of a reload that failed while the previous version still runs. */
		reloadHelp: string;
		problemsHelp: string;
		/** Rows under Details, after the target's. */
		extraFacts?: (location: L) => FactRow[];
		/** The actions a person can take on the location, on a line of their own. */
		actions: Snippet<[L]>;
		/** What else is wrong with the location, below a failed deploy or load. */
		alerts?: Snippet<[L]>;
		/** A fact worth showing without opening Details, after the word itself. */
		detailsNote?: Snippet<[L]>;
		problemList: Snippet<[P[], string]>;
	} = $props();

	const detail = $derived(location.data ?? null);
	let problemView = $state<'open' | 'all'>('open');
	const problemRows = $derived((problems.data ?? []).filter((e) => problemView === 'all' || e.active));
	const openProblems = $derived((problems.data ?? []).filter((e) => e.active).length);
	const processes = $derived(summariseProcesses(detail?.instances ?? []));
	const running = $derived(processes.live[0] ?? null);
	const verdict = $derived(detail ? verdictOf(detail) : null);

	const instanceTone: Record<LocationProcess['state'], string> = {
		live: 'var(--sb-success)',
		stale: 'var(--sb-warning)',
		gone: 'var(--sb-text-faint)'
	};
	const instanceLabel: Record<LocationProcess['state'], string> = { live: 'Running', stale: 'Not checking in', gone: 'Stopped' };
</script>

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
				<span class="muted">· {targetLabel(detail)}</span>
				<span class="right">
					{#if verdict}
						<span title={verdict.help} data-testid="location-headline"><StatusLabel tone={verdict.color} label={verdict.label} /></span>
					{/if}
					{#if openProblems}<a class="count" href="#problems">{plural(openProblems, 'problem')}</a>{/if}
				</span>
			</div>

			<div class="line muted">
				{#if detail.snapshot}
					<span title="Snapshot {detail.snapshot.id}, generation {detail.snapshot.generation}, deployed {formatStamp(detail.snapshot.publishedAt)}">
						<!-- A deploy not made from git has no commit or author, so each part shows only with its value. -->
						<b class="fg">Version {detail.snapshot.generation}</b>{#if detail.snapshot.gitRevision} · commit <code>{detail.snapshot.gitRevision}</code>{#if detail.snapshot.gitDirty}{' '}<span class="warn">with uncommitted changes</span>{/if}{/if}
						{#if detail.snapshot.gitAuthor}· by {detail.snapshot.gitAuthor}{/if} · deployed {formatAgo(detail.snapshot.publishedAt, now)} · {deployedWith(detail)}
					</span>
				{:else}
					Nothing deployed yet
				{/if}
			</div>

			<div class="line">
				<span class="muted">
					{#if processes.live.length === 1 && running}
						<b class="fg">Running</b> ·
						{#if detail.imageId === null}<span title="Runs start as local processes, not containers">local process</span> ·{/if}
						<span title={formatStamp(running.lastSeenAt)}>last check-in {formatAgo(running.lastSeenAt, now)}</span>
					{:else if processes.live.length > 1}
						<b class="fg" title="Usually a deploy in progress; the new one takes over once it loads">{processes.live.length} processes running</b>
					{:else if detail.releaseRefusal}
						<!-- copy-allow: consequence warning -->
						<b class="err">Refused by the server</b> · no runs can start ·
						<span data-testid="release-refusal" title={formatStamp(detail.releaseRefusal.refusedAt)}>{detail.releaseRefusal.reason} ({formatAgo(detail.releaseRefusal.refusedAt, now)})</span>
					{:else}
						<!-- copy-allow: consequence warning -->
						<b class="err">Not running</b> · no runs can start
					{/if}
				</span>
			</div>

			<div class="line strip" data-testid="location-actions">
				{@render actions(detail)}
			</div>

			{#if processes.listed.length}
				<ul class="processes">
					{#each processes.listed as i (i.id)}
						<li class:off={i.state === 'gone'}>
							<StatusLabel tone={instanceTone[i.state]} label={instanceLabel[i.state]} muted={i.state !== 'live'} />
							<code class="muted" title={i.id}>{i.id}</code>
							<span class="muted">last check-in <RelativeTime value={formatAgo(i.lastSeenAt, now)} exact={formatStamp(i.lastSeenAt)} /></span>
						</li>
					{/each}
				</ul>
			{/if}

			{#if detail.failedDeploy}
				<details class="alert">
					<summary>
						<TriangleAlertIcon size={14} />
						<span class="summary-text">
							<b>Deploy failed {formatAgo(detail.failedDeploy.attemptedAt, now)}</b>
							· {detail.health === 'falling_back' ? `on version ${detail.snapshot ? detail.snapshot.generation : 'before'}` : 'runs held'}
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
						<b title={reloadHelp}>Reload failed</b> · on version {detail.snapshot ? detail.snapshot.generation : 'before'}
					</span>
				</div>
			{/if}
			{@render alerts?.(detail)}
			{#snippet poolCaps()}
				<span class="pool-caps">
					{#each detail.poolCapWarnings as w, i (`${w.jobKey}:${w.pool}`)}
						<span title={w.message}>{i ? ' · ' : ''}{w.kind} <a href={to(`/jobs/${w.jobKey}`)}>{w.jobKey}</a> takes {w.amount} of pool {w.pool}; capped at {w.cap}, so it runs alone in that pool</span>
					{/each}
				</span>
			{/snippet}
			<details class="facts">
				<summary>Details{@render detailsNote?.(detail)}{#if detail.poolCapWarnings.length}<span class="faint">&nbsp;·&nbsp;{plural(detail.poolCapWarnings.length, 'pool cap note')}</span>{/if}</summary>
				<div class="facts-body">
					<KeyValues
						rows={[
							{ label: 'Location ID', value: detail.id, mono: true },
							{ label: 'Target', value: targetDetail(detail) },
							...(extraFacts?.(detail) ?? []),
							detail.poolCapWarnings.length && { label: 'Pool caps', help: 'This server’s pool_caps lower a pool’s limit below what these jobs ask for; each takes the whole pool, so it runs alone in it.', content: poolCaps }
						].filter((row) => !!row)}
					/>
				</div>
			</details>
		</header>

		<PageBody padding="24px">
			<div id="problems">
				<Panel
					title="Problems"
					help={problemsHelp}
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
					{@render problemList(problemRows, problemView === 'open' ? 'No open problems.' : 'No problems recorded for this location.')}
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
