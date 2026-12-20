<script lang="ts" generics="T extends string">
	// The UI's one row of tabs under a page or panel header.
	let {
		value = $bindable(),
		tabs,
		flush = false,
		onselect
	}: {
		value: T;
		tabs: { value: T; label: string; count?: number | string; title?: string }[];
		/** Inside a header that already has the padding and bottom border. */
		flush?: boolean;
		/** Called with the tab picked, e.g. to keep it in the URL. */
		onselect?: (value: T) => void;
	} = $props();

	// Whether tabs go on past the row's right edge, which then fades to say so.
	let row = $state<HTMLElement>();
	let width = $state(0);
	let more = $state(false);
	const measure = () => row && (more = row.scrollLeft + row.clientWidth < row.scrollWidth - 1);
	$effect(() => {
		void width;
		void tabs.length;
		measure();
	});
</script>

<div class="page-tabs" class:flush class:more role="tablist" bind:this={row} bind:clientWidth={width} onscroll={measure}>
	{#each tabs as t (t.value)}
		<button role="tab" aria-selected={value === t.value} class:on={value === t.value} title={t.title} onclick={() => ((value = t.value), onselect?.(t.value))}>
			{t.label}{#if t.count != null}<span>{t.count}</span>{/if}
		</button>
	{/each}
</div>

<style>
	/* One line that scrolls sideways when the tabs don't fit, as on a phone. The line under the row is a shadow
	   so a tab's underline is drawn over it inside the scroller. */
	.page-tabs {
		display: flex;
		flex: 0 0 auto;
		align-items: center;
		gap: 4px;
		padding: 0 16px;
		overflow-x: auto;
		scrollbar-width: thin;
		box-shadow: inset 0 -1px var(--border);
	}
	.page-tabs.more {
		mask-image: linear-gradient(to right, #000 calc(100% - 40px), transparent);
	}
	/* Its line lands on the header's own border. */
	.page-tabs.flush {
		margin-bottom: -1px;
		padding: 0;
	}
	button {
		display: inline-flex;
		flex: none;
		white-space: nowrap;
		align-items: center;
		gap: 6px;
		padding: 10px 8px;
		border-bottom: 2px solid transparent;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	button:hover {
		color: var(--foreground);
	}
	/* Inside the row, which scrolls and so clips what is drawn past it. */
	button:focus-visible {
		outline-offset: -2px;
	}
	button.on {
		border-color: var(--primary);
		color: var(--foreground);
	}
	span {
		color: var(--sb-text-faint);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
	}
</style>
