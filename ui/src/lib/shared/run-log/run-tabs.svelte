<script lang="ts" generics="T extends string">
	import { tick, untrack, type Snippet } from 'svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import PageTabs from '@sqlstack/ui-kit/list/page-tabs.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';

	// The pane under a run's tree: its tabs, what narrows them, and the body of the tab shown, which the app draws.
	// The log's tab follows new lines while it is at its newest one, and keeps its place through a filter.
	let {
		tabs,
		tab = $bindable(),
		log,
		chip = null,
		onshowall,
		logCount,
		logQuery,
		printed,
		active,
		memory,
		children
	}: {
		/** The tabs, each with its count once read and its hint. */
		tabs: { value: T; label: string; count?: number; title?: string }[];
		tab: T;
		/** Which tab is the log: the one that follows new lines. */
		log: T;
		/** What narrows the tab shown, as its chip says it, with the whole of it as its hint; null when nothing does. */
		chip?: { text: string; title: string } | null;
		/** The chip's button: show everything again. */
		onshowall: () => void;
		/** The log's rows in the stream shown, whatever its filter. */
		logCount: number;
		/** The text in the log's filter box. */
		logQuery: string;
		/** Whether the log shows what the run printed. */
		printed: boolean;
		/** Whether the run is still going: only then are lines new. */
		active: boolean;
		/** The page's memory, so Back restores where the log was scrolled. */
		memory: Record<string, unknown>;
		/** The body of the tab shown. */
		children: Snippet;
	} = $props();

	// svelte-ignore state_referenced_locally
	const mem = memory;

	// ---- the log follows new lines while it is at the bottom ----
	let scroller = $state<HTMLDivElement>();
	// A running run's log opens at its newest line; a finished run's at its first.
	let atBottom = $state(untrackActive());
	function untrackActive() {
		return active;
	}
	let seen = $state(0);
	const fresh = $derived(Math.max(0, logCount - seen));
	// Where the log was scrolled, put back once its rows are in.
	let restored = !('logScroll' in mem);
	$effect(() => {
		if (restored || !scroller || !logCount) return;
		restored = true;
		const top = mem.logScroll as number;
		void tick().then(() => scroller && (scroller.scrollTop = top));
	});
	function onscroll() {
		if (!scroller) return;
		if (restored) mem.logScroll = scroller.scrollTop;
		atBottom = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 24;
		if (atBottom) seen = logCount;
	}
	async function toBottom() {
		await tick();
		if (!scroller) return;
		fitTop();
		atBottom = true;
		seen = logCount;
		// The table draws the rows in view once it sees the scroll; fit again against those.
		requestAnimationFrame(() => atBottom && fitTop());
	}
	// At its newest line the log's top row would sit part-way under its pinned header (or its toolbar, where the
	// header scrolls). A gap below the last row, as tall as what shows of that row, scrolls it wholly under instead.
	let tailEl = $state<HTMLDivElement>();
	function fitTop() {
		if (!scroller || tab !== log) return;
		if (tailEl) tailEl.style.height = '0px';
		scroller.scrollTop = scroller.scrollHeight;
		const cover = (scroller.querySelector('.sb-table-scroll.pins thead th') ?? scroller.querySelector('.log-head'))?.getBoundingClientRect().bottom;
		if (!tailEl || cover === undefined) return;
		const row = [...scroller.querySelectorAll('.log tbody > tr:not(.spacer)')].map((r) => r.getBoundingClientRect()).find((r) => r.height && r.bottom > cover + 0.5);
		// A row opened to its details is taller than the pane can spare below the last line: it stays cut, as before.
		if (!row || row.top >= cover - 0.5 || row.height > 40) return;
		tailEl.style.height = `${row.bottom - cover}px`;
		scroller.scrollTop = scroller.scrollHeight;
	}
	// Fit again while following when the header starts or stops pinning, which waits on the table measuring its
	// panel, and when the log's pane is resized.
	$effect(() => {
		const el = scroller;
		const table = tailEl?.parentElement?.querySelector('.log')?.closest('.sb-table-scroll');
		if (!el || !table) return;
		const refit = () => atBottom && fitTop();
		const sized = new ResizeObserver(refit);
		sized.observe(el);
		const pinning = new MutationObserver(refit);
		pinning.observe(table, { attributes: true, attributeFilter: ['class'] });
		return () => (sized.disconnect(), pinning.disconnect());
	});
	// A filter turned on keeps the log's place; turned off again, the log goes back to where it was.
	const filterOn = $derived(!!logQuery.trim());
	let placeBefore: number | null = null;
	$effect(() => {
		const on = filterOn;
		untrack(() => {
			if (!scroller) return;
			if (on && placeBefore === null) placeBefore = scroller.scrollTop;
			if (!on && placeBefore !== null) {
				const top = placeBefore;
				placeBefore = null;
				void tick().then(() => scroller && (scroller.scrollTop = top));
			}
		});
	});
	// A new filter or the printed-output switch changes what is shown, not what is new.
	let shownKey = '';
	$effect(() => {
		const key = `${logQuery.trim()}|${printed}`;
		if (key === shownKey) return;
		shownKey = key;
		seen = untrackCount();
	});
	function untrackCount() {
		return logCount;
	}
	$effect(() => {
		void logCount;
		if (tab !== log) return;
		// Only a run still going adds lines; a finished run's log arrives in parts, which are not new.
		if (!active) seen = logCount;
		if (atBottom) void toBottom();
	});
</script>

<div class="bar">
	<PageTabs flush bind:value={tab} {tabs} />
	{#if chip}
		<span class="chip" title={chip.title}>
			Filtered to <b>{chip.text}</b>
			<Button variant="ghost" size="icon-xs" class="rounded-full" onclick={onshowall} aria-label="Show all" title="Show the whole log"><XIcon /></Button>
		</span>
	{/if}
</div>

<div class="log-area">
<PageBody padding="0" bind:scroller {onscroll}>
	{@render children()}
	{#if tab === log}<div bind:this={tailEl} aria-hidden="true"></div>{/if}
</PageBody>
{#if tab === log && !atBottom && fresh > 0}
	<!-- raw-button: the jump to the newest lines, floating over the log -->
	<button class="new-lines" onclick={toBottom} data-testid="new-lines">↓ {plural(fresh, 'new line')}</button>
{/if}
</div>

<style>
	.log-area {
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	.new-lines {
		position: absolute;
		right: 18px;
		bottom: 12px;
		padding: 4px 12px;
		border-radius: 999px;
		background: var(--primary);
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.25);
		color: var(--primary-foreground);
		font-size: 12px;
		font-weight: 500;
	}
	.bar {
		display: flex;
		flex: 0 0 auto;
		align-items: center;
		gap: 2px;
		padding: 0 16px;
		border-bottom: 1px solid var(--border);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-left: 12px;
		padding: 1px 4px 1px 9px;
		border: 1px solid color-mix(in srgb, var(--primary) 40%, var(--border));
		border-radius: 999px;
		background: color-mix(in srgb, var(--primary) 8%, transparent);
		font-size: 12px;
	}
	.chip b {
		font-family: var(--font-mono);
		font-size: 11.5px;
		font-weight: 500;
	}
</style>
