<script lang="ts">
	// MOCK-UP (mock/group-run-ui): the `?scenario=nightly` replay's speed, and how far tonight's run has got.
	import type { MockReplay } from '$lib/api/mock/nightly-client';
	import { app } from '$lib/state/app.svelte';
	import { to } from '$lib/paths';

	let { replay }: { replay: MockReplay } = $props();
	// svelte-ignore state_referenced_locally
	let speed = $state(replay.speed);
	const at = $derived((void app.now, replay.progress()));
	const clock = (s: number) => `${Math.floor(s / 3600)}:${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
	function set(next: number) {
		replay.setSpeed(next);
		speed = next;
	}
</script>

<div class="replay" data-testid="mock-replay">
	<span class="tag">Mock-up replay</span>
	<a href={to(`/runs/${replay.runId}`)}>Tonight’s run</a>
	<span class="time">{clock(Math.min(at.sim, at.end))} of {clock(at.end)}</span>
	<span class="speeds" role="group" aria-label="Replay speed">
		{#each [1, 5, 20] as s (s)}<button class:on={speed === s} onclick={() => set(s)}>{s}×</button>{/each}
	</span>
</div>

<style>
	.replay {
		position: fixed;
		right: 16px;
		bottom: 14px;
		z-index: 60;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 5px 6px 5px 10px;
		border: 1px solid var(--border);
		border-radius: 3px;
		background: var(--card);
		box-shadow: 0 4px 14px rgb(0 0 0 / 25%);
		font-size: 12px;
	}
	.tag {
		color: var(--sb-text-faint);
		font-size: 11px;
		letter-spacing: 0.02em;
		text-transform: uppercase;
	}
	a {
		color: var(--primary);
	}
	.time {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.speeds {
		display: flex;
		border: 1px solid var(--input);
		border-radius: 2px;
	}
	.speeds button {
		padding: 2px 9px;
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.speeds button.on {
		background: var(--primary);
		color: var(--primary-foreground);
	}
</style>
