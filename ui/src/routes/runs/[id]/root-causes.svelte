<script lang="ts">
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import { formatClock, formatStamp } from '$lib/format/time';
	import { nodeLabel } from '$lib/operate/labels';
	import { attemptFailure } from '$lib/run/failure';
	import { app } from '$lib/state/app.svelte';
	import type { RootCause } from './utils/job-outcomes';

	// A group run's root causes under its title, one line: the job that failed on its own account, what
	// failed or why its run stopped, and how many jobs it held back. A job's name opens it in the panel;
	// past two causes the rest are a count, which shows the failed jobs in the tree.
	let { causes, onopen, onmore }: { causes: RootCause[]; onopen: (runId: string) => void; onmore: () => void } = $props();

	const SHOWN = 2;
	const what = (c: RootCause) => {
		// Its latest attempt failed before any node could: that attempt says why, not an earlier one's nodes.
		const before = attemptFailure(c.run);
		if (before) return before;
		const [first, ...rest] = c.failedNodes;
		// A run that stopped short says why: the node building then failed with no error of its own.
		const why = c.stopped || !first ? c.run.statusReason : null;
		const failed = first ? `${nodeLabel(first.nodeKey)} failed${rest.length ? ` (+${rest.length})` : ''}` : null;
		return [failed, why].filter(Boolean).join(': ') || 'failed';
	};
</script>

{#if causes.length}
	<section class="causes" aria-label="Root causes" data-testid="root-causes">
		<CircleXIcon class="x" size={14} aria-hidden="true" />
		<span class="line">
			{#each causes.slice(0, SHOWN) as c, i (c.run.id)}
				{#if i}<span class="sep">·</span>{/if}
				<span class="cause" data-testid="root-cause">
					<!-- raw-button: opens the job in the panel beside the page -->
					<button class="job" onclick={() => onopen(c.run.id)} title="Open {c.run.jobKey} in the panel">{c.run.jobKey ?? c.run.id}</button>
					<span class="what">{what(c)}</span>
					{#if c.run.endedAt}<span class="faint" title={formatStamp(c.run.endedAt)}>at {formatClock(c.run.endedAt, app.now)}</span>{/if}
					{#if c.heldBack}<span class="faint">· held back {c.heldBack === 1 ? '1 job' : `${c.heldBack} jobs`}</span>{/if}
				</span>
			{/each}
		</span>
		<!-- raw-button: shows the failed jobs in the tree -->
		{#if causes.length > SHOWN}<button class="more" onclick={onmore} title="Show the failed jobs in the tree">+{causes.length - SHOWN} more</button>{/if}
	</section>
{/if}

<style>
	.causes {
		display: flex;
		flex: 0 0 auto;
		min-width: 0;
		align-items: center;
		gap: 8px;
		padding: 6px 24px;
		border-bottom: 1px solid var(--border-subtle);
		background: color-mix(in srgb, var(--sb-error) 2.5%, var(--background));
		font-size: 12.5px;
	}
	.causes :global(.x) {
		flex: none;
		color: var(--sb-error);
	}
	.line {
		overflow: hidden;
		min-width: 0;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sep {
		margin: 0 8px;
		color: var(--sb-text-faint);
	}
	.job {
		color: var(--sb-error);
		font-family: var(--font-mono);
		font-weight: 500;
	}
	.job:hover,
	.more:hover {
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.what {
		margin-left: 6px;
	}
	.faint,
	.more {
		margin-left: 6px;
		color: var(--muted-foreground);
	}
	.more {
		flex: none;
	}
</style>
