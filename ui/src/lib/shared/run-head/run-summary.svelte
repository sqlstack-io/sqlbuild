<script lang="ts">
	import { groupedCount, plural } from '@sqlstack/ui-kit/counts';
	import { barTitle, segments, type Fig, type FigLine } from './figures';

	// What the run did, on its own line under the title. A group shows its jobs, then its nodes, each a bar
	// of its states and beside it only what needs a look: failures, blocked jobs, warnings and what runs;
	// the bar and its title carry the rest, and a run with none of those names its outcome (12 succeeded).
	// A single job's run has room on one line for every state, its quick filters (skipped, built, waiting).
	// While the run goes, failed and running keep their slots at zero (faint), every number is as wide as
	// the total's, and jobs and nodes are two rows, so nothing moves. Each figure applies its filter and takes
	// it off again; it reads as pressed whenever the filter is applied. The app says what the counts are:
	// `jobs` is a group's line, null for a single job's run, `nodes` the nodes' line, and `live` whether the run goes.
	let { jobs, nodes, live }: { jobs: FigLine | null; nodes: FigLine; live: boolean } = $props();

	const n = (x: number) => groupedCount(x);
	/** Slots are as wide as the larger total's figures, so the jobs' and the nodes' line up. */
	const widest = $derived(Math.max(jobs?.total ?? 0, nodes.total));
</script>


{#snippet line(unit: string, total: number, figs: Fig[], bar: Fig[], testid: string | undefined)}
	<span class="group-figs">
		<span class="unit">{plural(total, unit)}</span>
		<span class="bar" title={barTitle(bar, total, unit)} aria-hidden="true">
			{#each segments(bar, total) as seg (seg.key)}<i style:flex-grow={seg.share} style:background={seg.colour}></i>{/each}
		</span>
		<span class="slots">
		{#each figs as f (f.key)}
			<span class="part" style:min-width={live ? `${n(widest).length + f.word.length + 1}ch` : undefined}
				>{#if f.n || f.on}<a
						class="fig {f.tone ?? ''}"
						class:on={f.on}
						aria-current={f.on ? 'true' : undefined}
						data-testid={testid}
						href="?show={f.key}"
						onclick={(ev) => {
							ev.preventDefault();
							f.toggle();
						}}
						title={f.title}><span class="num">{n(f.n)}</span> {f.word}</a
					>{:else}<span class="fig zero"><span class="num">0</span> {f.word}</span>{/if}{#if f.note}<span class="faint">{` (${f.note})`}</span>{/if}</span
			>
		{/each}
		</span>
	</span>
{/snippet}

<div class="summary" class:rows={live && !!jobs} data-testid="run-summary">
	{#if jobs}
		{@render line('job', jobs.total, jobs.figs, jobs.bar, 'job-count')}
	{/if}
	{#if nodes.total}
		{@render line('node', nodes.total, nodes.figs, nodes.bar, undefined)}
	{:else}
		<span class="faint">{live ? 'Starting…' : 'No nodes ran.'}</span>
	{/if}
</div>

<style>
	.summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 32px;
		font-size: 12.5px;
	}
	/* A group's jobs and nodes as two rows of one grid, units and bars aligned, so the header's height is the
	   same from the run's first second to its last. */
	.summary.rows {
		display: grid;
		grid-template-columns: auto auto 1fr;
		gap: 4px 12px;
	}
	.summary.rows .group-figs {
		display: contents;
	}
	.summary.rows .slots {
		display: inline-flex;
		gap: 4px 12px;
	}
	/* In a narrow window the figures wrap onto another line, each whole, rather than running off the page. */
	.slots {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 12px;
	}
	.group-figs {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 12px;
		white-space: nowrap;
	}
	/* On a phone the figures, and a figure's note, go under the bar when they don't fit beside it. */
	@media (max-width: 767px) {
		.group-figs,
		.slots {
			flex-wrap: wrap;
			row-gap: 4px;
			min-width: 0;
		}
		.part {
			white-space: normal;
		}
	}
	.unit {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	/* The run's states as one bar: what is still to come is the empty track. */
	.bar {
		display: inline-flex;
		width: 96px;
		height: 6px;
		overflow: hidden;
		border-radius: 999px;
		background: color-mix(in srgb, var(--foreground) 9%, transparent);
	}
	.bar i {
		flex-basis: 0;
		min-width: 2px;
		transition: flex-grow 0.4s ease;
	}
	@media (prefers-reduced-motion: reduce) {
		.bar i {
			transition: none;
		}
	}
	/*
	 * A figure is plain text in its meaning's colour, underlined on hover. While its filter is on it is a
	 * soft pill (tint fill, no border, fully round). The pill's room is always reserved: padding with an
	 * equal negative margin, so pressing it moves nothing.
	 */
	.fig {
		--tone: var(--foreground);
		margin: 0 -8px;
		padding: 2px 8px;
		border-radius: 999px;
		color: var(--foreground);
		cursor: pointer;
		line-height: 20px;
	}
	/* While the run goes, each slot holds room for its count at the total's width, so a count growing moves nothing after it. */
	.part {
		display: inline-block;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.fig:hover {
		text-decoration: underline;
	}
	.fig.on {
		background: color-mix(in srgb, var(--tone) 13%, transparent);
		text-decoration: none;
	}
	.fig.err {
		--tone: var(--sb-error);
		color: var(--sb-error);
	}
	.fig.warn {
		--tone: var(--sb-warning);
		color: var(--sb-warning);
	}
	.fig.muted {
		--tone: var(--sb-text-faint);
		color: var(--muted-foreground);
	}
	.fig.run {
		--tone: var(--sb-running);
		color: var(--sb-running);
	}
	.fig.zero {
		color: var(--sb-text-faint);
		cursor: default;
		opacity: 0.7;
	}
	.fig.zero:hover {
		text-decoration: none;
	}
	.faint {
		color: var(--sb-text-faint);
	}
</style>
