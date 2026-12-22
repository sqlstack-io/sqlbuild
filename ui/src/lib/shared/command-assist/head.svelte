<script lang="ts">
	// The line above a list of suggestions: what it lists, how many, and the keys.
	import type { Assist } from '../command-assist';

	let { result }: { result: Assist } = $props();
</script>

<div class="head">
	<span class="title">{#if result.kind === 'var-value'}Values for <code>{result.title}</code>{:else}{result.title}{/if}</span>
	{#if result.kind !== 'var-value' && !result.miss}<span class="count">{result.items.length}</span>{/if}
	<!-- Beside a calendar, Down from the last row goes on into it. -->
	<span class="keys"><kbd>↑</kbd><kbd>↓</kbd> move {#if result.dates}<kbd>↓</kbd> calendar{/if} <kbd>Tab</kbd> insert <kbd>Esc</kbd> close</span>
</div>

<style>
	.head {
		flex: none;
		display: flex;
		align-items: baseline;
		gap: 8px;
		padding: 7px 12px 6px;
		border-bottom: 1px solid var(--border);
		font-size: 11.5px;
	}
	.title {
		color: var(--foreground);
		font-weight: 600;
	}
	code {
		font-family: var(--font-mono);
	}
	.count {
		color: var(--sb-text-faint);
		font-variant-numeric: tabular-nums;
	}
	.keys {
		margin-left: auto;
		color: var(--sb-text-faint);
		font-size: 11px;
		white-space: nowrap;
	}
	kbd {
		margin: 0 2px 0 8px;
		padding: 0 4px;
		border: 1px solid var(--border);
		border-radius: 4px;
		background: var(--sb-inset);
		font-family: var(--font-mono);
		font-size: 10.5px;
	}
	kbd + kbd {
		margin-left: 0;
	}
	/* Touch has no arrow keys, Tab or Esc to hint at. */
	@media (pointer: coarse) {
		.keys {
			display: none;
		}
	}
</style>
