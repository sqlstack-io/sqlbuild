<script lang="ts">
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import { formatClock, formatStamp } from '@sqlstack/ui-kit/time';
	import { causeLine, type RootCause } from '../run-tree/job-outcomes';

	// A group run's root causes under its title, one line: the job that failed on its own account, what
	// failed or why its run stopped, and the jobs it held back. A job's name opens it in the panel; past two
	// causes the rest are a count, which shows the failed jobs in the tree, and past two held jobs the rest are a
	// count, which shows the blocked jobs.
	// `clock` is the app's clock, which says whether a cause ended today.
	let { causes, clock: appClock, onopen, onmore, onblocked }: { causes: RootCause[]; clock: { readonly now: number }; onopen: (runId: string) => void; onmore: () => void; onblocked: () => void } = $props();
	// Held once: each cause reads `now` on every tick, and reading it through the prop would add a call per read.
	// svelte-ignore state_referenced_locally
	const clock = appClock;

	const SHOWN = 2;
	const HELD_SHOWN = 2;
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
					<span class="what">{causeLine(c)}</span>
					{#if c.run.endedAt}<span class="faint" title={formatStamp(c.run.endedAt)}>at {formatClock(c.run.endedAt, clock.now)}</span>{/if}
					{#if c.held.length}
						<span class="faint held" data-testid="held-back">· held back
							{#each c.held.slice(0, HELD_SHOWN) as h, j (h.id)}{#if j}<span>,&nbsp;</span>{/if}<!-- raw-button: opens the held-back job in the panel --><button class="job held-job" onclick={() => onopen(h.id)} title="Open {h.jobKey} in the panel">{h.jobKey ?? h.id}</button>{/each}
							<!-- raw-button: shows the blocked jobs in the tree -->
							{#if c.held.length > HELD_SHOWN}<button class="more" onclick={onblocked} title="Show the blocked jobs in the tree">+{c.held.length - HELD_SHOWN}</button>{/if}
						</span>
					{/if}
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
	/* At phone width the line wraps instead, so what a failure held back is still read. */
	@media (max-width: 767px) {
		.causes {
			align-items: flex-start;
		}
		.causes :global(.x) {
			margin-top: 2px;
		}
		.line {
			white-space: normal;
		}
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
	/* A job held back failed nothing of its own: named quietly, beside the cause that held it. */
	.held-job {
		color: var(--foreground);
		font-weight: 400;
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
