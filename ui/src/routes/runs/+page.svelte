<script lang="ts">
	import { to } from '$lib/paths';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { goto } from '$app/navigation';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { app } from '$lib/state/app.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import RunTimeline from '$lib/components/timeline/run-timeline.svelte';
	import UnreadableRuns from '$lib/components/operate/unreadable-runs.svelte';
	import { planHref } from '$lib/run/command';
	import { createResource } from '$lib/state/resource.svelte';
	import BulkBar from './bulk-bar.svelte';
	import RunList from './run-list.svelte';
	import RunQueue from './run-queue.svelte';
	import RunsToolbar from './runs-toolbar.svelte';
	import { createRunsState } from './state.svelte';
	import type { TokenKey } from './types';
	import { addToken } from './utils';

	const list = createRunsState();
	const queue = createResource((client, scope) => (client.supports('listQueue') ? client.listQueue(scope) : Promise.resolve([])), ['runs']);
	let timelineQuery = $state('');

	const p = $derived(list.params);
	/** A view the server can't load falls back to the list. */
	const shown = $derived(p.view === 'timeline' && app.client.supports('timeline') ? 'timeline' : p.view === 'queue' && app.client.supports('listQueue') ? 'queue' : 'list');
	const matchingActive = $derived(p.tab === 'active' ? (list.counts?.active ?? null) : p.tab === 'queued' ? (list.counts?.queued ?? null) : null);
	const filtered = $derived(p.q.trim() !== '' || p.range !== 'any');
	const emptyText = $derived.by(() => {
		if (filtered) return 'No runs match these filters. Clear a filter or widen the date range.';
		if (p.tab === 'active') return 'Nothing is running or waiting right now.';
		if (p.tab === 'queued') return 'Nothing queued.';
		if (p.tab === 'failed') return 'No failed runs.';
		if (p.tab === 'cancelled') return 'No cancelled runs.';
		return 'No runs yet.';
	});

	function filterBy(key: TokenKey, value: string) {
		list.update({ q: addToken(p.q, key, value), view: 'list' });
	}
</script>

<AppTopbar title="Runs">
	{#if app.client.supports('launchAdhocRun')}
		<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref()))}><PlayIcon class="size-3.5 fill-current stroke-none" />New run</GatedButton>
	{/if}
</AppTopbar>

<RunsToolbar {list} queued={queue.data ? queue.data.length : queue.error ? null : undefined} />

{#if shown === 'timeline'}
	<div class="timeline-page"><RunTimeline bind:query={timelineQuery} /></div>
{:else if shown === 'queue'}
	<UnreadableRuns runs={list.unreadable} />
	<RunQueue entries={queue.data ?? []} resource={queue} />
{:else}
	<BulkBar {list} {matchingActive} />
	<UnreadableRuns runs={list.unreadable} />
	<RunList {list} onfilter={filterBy} {emptyText} />
{/if}


<style>
	.timeline-page {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
</style>
