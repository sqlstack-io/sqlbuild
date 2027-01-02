<script lang="ts">
	import { openRow, to } from '$lib/paths';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { app } from '$lib/state/app.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import RunTimeline from '@sqlstack/dagnet-ui/run-timeline.svelte';
	import { readTimeline } from '$lib/operate/timeline';
	import UnreadableRuns from '@sqlstack/dagnet-ui/unreadable-runs.svelte';
	import type { Run } from '$lib/api';
	import { narrowingTag } from '$lib/operate/labels';
	import { parseCommand, planHref, selectionHref, shellQuote } from '$lib/run/command';
	import { auditCaveat } from '$lib/status';
	import { createResource } from '$lib/state/resource.svelte';
	import BulkBar from '@sqlstack/dagnet-ui/runs-list/bulk-bar.svelte';
	import type { RunsHost } from '@sqlstack/dagnet-ui/runs-list/host';
	import RunList from '@sqlstack/dagnet-ui/runs-list/run-list.svelte';
	import RunsToolbar from '@sqlstack/dagnet-ui/runs-list/runs-toolbar.svelte';
	import { createRunsState } from '@sqlstack/dagnet-ui/runs-list/state.svelte';
	import RunQueue from './run-queue.svelte';

	// What the list needs of this app; the getters keep it reading the live state.
	const host: RunsHost = {
		get url() {
			return page.url;
		},
		replaceUrl: (url) => void goto(url, { replaceState: true, noScroll: true, keepFocus: true }),
		open: (path) => void goto(to(path)),
		to,
		openRow,
		get scope() {
			return app.scope;
		},
		get now() {
			return app.now;
		},
		get connection() {
			return app.connection;
		},
		get userName() {
			return app.user?.name ?? null;
		},
		can: (capability) => app.can(capability),
		supports: (method) => app.client.supports(method),
		get client() {
			return app.client;
		},
		// On a feed that sends run rows, every run change also arrives as `run:<id>` with them; one without them reads the page.
		onChange: (handler) =>
			app.client.changes.subscribe(({ channel, runRows, runDelta }) => {
				if (!runRows) return handler(channel);
				if (channel === 'runs') return;
				if (channel.startsWith('run:') && !runDelta) return handler('runs');
				handler(channel, runDelta);
			}),
		selectionHref,
		cli: 'sqb',
		commandSelection: (command) => parseCommand(command.map(shellQuote).join(' ')).select,
		narrowingTag,
		// A run of this server's carries the audit failures it let through.
		caveatOf(run: Run) {
			return auditCaveat(run.status, run.ignoredAuditFailures);
		}
	};
	const list = createRunsState(host);
	const queue = createResource((client, scope) => (client.supports('listQueue') ? client.listQueue(scope) : Promise.resolve([])), ['runs']);
	let timelineQuery = $state('');

	const p = $derived(list.params);
	/** A view the server can't load falls back to the list. */
	const shown = $derived(p.view === 'timeline' && app.client.supports('timeline') ? 'timeline' : p.view === 'queue' && app.client.supports('listQueue') ? 'queue' : 'list');
	const matchingActive = $derived(p.tab === 'active' ? (list.counts?.active ?? null) : p.tab === 'queued' ? (list.counts?.queued ?? null) : null);
</script>

<AppTopbar title="Runs">
	{#if app.client.supports('launchAdhocRun')}
		<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref()))}><PlayIcon class="size-3.5 fill-current stroke-none" />New run</GatedButton>
	{/if}
</AppTopbar>

<RunsToolbar {list} queued={queue.data ? queue.data.length : queue.error ? null : undefined} />

{#if shown === 'timeline'}
	<div class="timeline-page"><RunTimeline read={readTimeline} {to} bind:query={timelineQuery} /></div>
{:else if shown === 'queue'}
	<UnreadableRuns runs={list.unreadable} />
	<RunQueue entries={queue.data ?? []} resource={queue} />
{:else}
	<BulkBar {list} {matchingActive} />
	<UnreadableRuns runs={list.unreadable} />
	<RunList {list} noRuns="No runs yet." />
{/if}


<style>
	.timeline-page {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
</style>
