<script lang="ts">
	// MOCK-UP (mock/group-run-ui): a group run's member jobs down the left, as GitHub Actions and Buildkite
	// list a workflow's jobs: failed first, then running, then queued and the rest. "All" is the whole run;
	// picking a job scopes the timeline, the graph and the log to it.
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import CircleDashedIcon from '@lucide/svelte/icons/circle-dashed';
	import LoaderCircleIcon from '@lucide/svelte/icons/loader-circle';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import { app } from '$lib/state/app.svelte';
	import { spanText, type MemberSummary } from './utils/group-members';

	let { members, value = $bindable(null), total }: { members: MemberSummary[]; value?: string | null; total: number } = $props();

	const failedCount = $derived(members.filter((m) => m.counts.failed).length);
	const durationOf = (m: MemberSummary) => (m.start == null ? null : spanText((m.end ?? app.now) - m.start));
</script>

<nav class="rail" aria-label="Member jobs">
	<button class="item all" class:on={value === null} onclick={() => (value = null)} aria-current={value === null}>
		<LayersIcon size={14} />
		<span class="name">All jobs</span>
		<span class="meta">{members.length}{failedCount ? ` · ${failedCount} failing` : ''}</span>
	</button>
	<div class="list">
		{#each members as m (m.run.id)}
			{@const s = m.run.status}
			<button class="item" class:on={value === m.run.id} onclick={() => (value = value === m.run.id ? null : m.run.id)} aria-current={value === m.run.id} title="{m.key}: {m.counts.total.toLocaleString('en')} nodes{m.waitingFor.length ? ` · waits for ${m.waitingFor.join(', ')}` : ''}">
				<span class="icon s-{s}">
					{#if s === 'failed' || s === 'presumed_failed'}<CircleXIcon size={14} />
					{:else if s === 'success'}<CircleCheckIcon size={14} />
					{:else if s === 'running' || s === 'launched'}<LoaderCircleIcon size={14} />
					{:else}<CircleDashedIcon size={14} />{/if}
				</span>
				<span class="name">{m.key}</span>
				{#if m.counts.failed}<span class="failed">{m.counts.failed} failed</span>{/if}
				<span class="meta dur">{durationOf(m) ?? (s === 'queued' ? 'queued' : '')}</span>
			</button>
		{/each}
	</div>
	<p class="foot">{total.toLocaleString('en')} nodes in {members.length} jobs</p>
</nav>

<style>
	.rail {
		display: flex;
		width: 284px;
		min-height: 0;
		flex: none;
		flex-direction: column;
		border-right: 1px solid var(--border-subtle);
		background: var(--sb-surface-low);
	}
	.list {
		min-height: 0;
		flex: 1;
		overflow-y: auto;
		padding-bottom: 6px;
	}
	.item {
		display: grid;
		width: 100%;
		align-items: center;
		grid-template-columns: 16px minmax(0, 1fr) auto auto;
		gap: 8px;
		padding: 5px 12px;
		border-left: 2px solid transparent;
		color: var(--foreground);
		font-size: 12.5px;
		text-align: left;
	}
	.item:hover {
		background: var(--accent);
	}
	.item.on {
		border-left-color: var(--primary);
		background: color-mix(in srgb, var(--primary) 10%, transparent);
	}
	.item.all {
		grid-template-columns: 16px minmax(0, 1fr) auto;
		padding-block: 9px;
		border-bottom: 1px solid var(--border-subtle);
		font-weight: 500;
	}
	.name {
		overflow: hidden;
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.all .name {
		font-family: inherit;
		font-size: 12.5px;
	}
	.meta {
		color: var(--sb-text-faint);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.dur {
		min-width: 4.6em;
		text-align: right;
	}
	.failed {
		color: var(--sb-error);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.icon {
		display: inline-flex;
		color: var(--sb-text-faint);
	}
	.icon.s-failed,
	.icon.s-presumed_failed {
		color: var(--sb-error);
	}
	.icon.s-success {
		color: var(--sb-success);
	}
	.icon.s-running,
	.icon.s-launched {
		color: var(--sb-running);
	}
	.icon.s-running :global(svg),
	.icon.s-launched :global(svg) {
		animation: spin 1.6s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.icon :global(svg) {
			animation: none !important;
		}
	}
	.foot {
		padding: 7px 12px;
		border-top: 1px solid var(--border-subtle);
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
</style>
