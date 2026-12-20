<script lang="ts" generics="L extends LocationRow">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import MapPinIcon from '@lucide/svelte/icons/map-pin';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import type { Snippet } from 'svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { LocationRow } from './locations';

	let { locations, now, opensDetail, to, openRow, verdictOf, target, extraColumn, extra }: {
		locations: Resource<L[]>;
		now: number;
		opensDetail: boolean;
		to: (path: string) => string;
		openRow: (event: MouseEvent, path: string) => void;
		verdictOf: (location: L) => { ok: boolean; color: string; label: string };
		target: Snippet<[L]>;
		extraColumn: TableColumn;
		extra: Snippet<[L, string]>;
	} = $props();

	let query = $state('');
	const all = $derived(locations.data ?? []);
	const filtered = $derived(all.filter((l) => !query.trim() || l.name.toLowerCase().includes(query.trim().toLowerCase())));
	const unhealthy = $derived(all.filter((l) => l.health !== null && !verdictOf(l).ok).length);
	const partialTitle = 'You need view on every node of this location to see its health, deploys and processes';
	const tableColumns = $derived<TableColumn[]>([
		{ id: 'location', label: 'Location', minWidth: 220 },
		{ id: 'health', label: 'Health', width: '170px' },
		{ id: 'version', label: 'Deployed version', width: '160px' },
		extraColumn,
		{ id: 'processes', label: 'Location processes', width: '180px' }
	]);
</script>

<ListToolbar
	loading={locations.data === undefined}
	bind:query
	placeholder="Search locations"
	total="{filtered.length} of {all.length} locations"
	counts={[{ tone: 'var(--sb-warning)', count: unhealthy, label: 'need attention' }]}
/>

<DataTable columns={tableColumns} rows={filtered} key={(l) => l.id} resource={locations} empty={all.length ? 'No locations match the search.' : 'No locations yet.'}>
	{#snippet row(l)}
				{@const opens = opensDetail && l.health !== null}
				<tr class:static={!opens} onclick={(e) => opens && openRow(e, `/locations/${l.id}`)}>
					<td>
						<div class="cell-name">
							<MapPinIcon size={15} strokeWidth={1.75} />
							<div class="min-w-0">
								{#if opens}<a href={to(`/locations/${l.id}`)}>{l.name}</a>{:else}{l.name}{/if}
								{@render target(l)}
							</div>
						</div>
					</td>
					<td>
						{#if l.health}
							{@const verdict = verdictOf(l)}
							<span data-testid="location-verdict"><StatusLabel tone={verdict.color} label={verdict.label} /></span>
						{:else}
							<span title={partialTitle}><StatusLabel tone="var(--sb-text-faint)" label="Unknown" muted /></span>
						{/if}
						{#if l.activeProblems}
							<div class="cell-desc"><a class="muted-link" href={to(`/locations/${l.id}#problems`)}>{plural(l.activeProblems, 'problem')}</a></div>
						{/if}
					</td>
					<td>
						{#if l.health === null}
							<span class="muted" title={partialTitle}>—</span>
						{:else if l.snapshot}
							<div title="Commit {l.snapshot.gitRevision} by {l.snapshot.gitAuthor}, deployed {formatStamp(l.snapshot.publishedAt)} (snapshot generation {l.snapshot.generation})">Version {l.snapshot.generation}</div>
							<div class="cell-desc">deployed {formatAgo(l.snapshot.publishedAt, now)}</div>
						{:else}
							<span class="muted">Nothing deployed yet</span>
						{/if}
					</td>
					<td>
						{@render extra(l, partialTitle)}
					</td>
					<td>
						{#if l.health === null}<span class="muted" title={partialTitle}>—</span>{:else}
							<StatusLabel tone={l.liveInstances ? 'var(--sb-text-faint)' : 'var(--sb-error)'} label={l.liveInstances === 1 ? 'running' : l.liveInstances === 0 ? 'not checking in' : `${l.liveInstances} running`} />
							{#if l.lastSeenAt}<div class="cell-desc"><RelativeTime value="checked in {formatAgo(l.lastSeenAt, now)}" exact={formatStamp(l.lastSeenAt)} /></div>{/if}
						{/if}
					</td>
				</tr>
	{/snippet}
</DataTable>

<style>
	tr.static {
		cursor: default;
	}
	.muted-link { color: var(--muted-foreground); }
	.muted-link:hover { color: var(--foreground); }
</style>
