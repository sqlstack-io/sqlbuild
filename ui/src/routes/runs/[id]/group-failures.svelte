<script lang="ts">
	// MOCK-UP (mock/group-run-ui): in place of the red banner, one quiet line per failing member: how many
	// of its nodes failed and the first reason. › scopes the page to that member and its errors.
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import type { MemberSummary } from './utils/group-members';

	let { members, onpick }: { members: MemberSummary[]; onpick: (runId: string) => void } = $props();
	const failing = $derived(members.filter((m) => m.counts.failed));
</script>

{#if failing.length}
	<ul class="failures" data-testid="group-failures">
		{#each failing as m (m.run.id)}
			<li>
				<button onclick={() => onpick(m.run.id)} title="Show {m.key} and its errors">
					<CircleXIcon size={13} />
					<span class="job">{m.key}</span>
					<span class="count">{m.counts.failed} failed{m.counts.skipped ? ` · ${m.counts.skipped} skipped` : ''} ›</span>
					{#if m.firstError}<span class="why">{m.firstError}</span>{/if}
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.failures {
		display: flex;
		flex-direction: column;
		padding: 2px 24px 8px;
	}
	button {
		display: flex;
		max-width: 100%;
		align-items: center;
		gap: 8px;
		padding: 2px 0;
		color: var(--foreground);
		font-size: 12.5px;
		text-align: left;
	}
	button :global(svg) {
		flex: none;
		color: var(--sb-error);
	}
	.job {
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
		font-weight: 500;
	}
	.count {
		flex: none;
		color: var(--sb-error);
		font-variant-numeric: tabular-nums;
	}
	button:hover .count {
		text-decoration: underline;
	}
	.why {
		overflow: hidden;
		color: var(--muted-foreground);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
