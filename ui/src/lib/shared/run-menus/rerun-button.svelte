<script lang="ts" generics="Row extends { key: string; label: string; description: string; count: string }">
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import Button, { buttonVariants } from '@sqlstack/ui-kit/button/button.svelte';
	import * as DropdownMenu from '@sqlstack/ui-kit/dropdown-menu';

	// The run header's Rerun: a menu when there is more than one thing to run again, each row saying what it reruns
	// and how much, else a plain button. The app says what the rows are and what picking one does.
	let {
		label,
		quiet = false,
		title,
		disabled,
		busy,
		rows,
		pick,
		go,
		opened,
		describe = 'plain',
		wide = false,
		separated,
		rowBlocked,
		rowNote,
		footnote = null
	}: {
		label: string;
		/** Drawn quietly, as when the run succeeded and a rerun is seldom wanted. */
		quiet?: boolean;
		/** Why it can't be used now, or what the plain button does. */
		title?: string;
		disabled: boolean;
		/** Whether its action is being sent; left out where the button never waits. */
		busy?: boolean;
		/** The menu's rows, read as it opens; without them it is a plain button that calls `go`. */
		rows?: () => readonly Row[];
		pick?: (row: Row) => void;
		go?: () => void;
		/** Called as the menu opens. */
		opened?: () => void;
		/** How a row's description fits: on one line as written, cut to one line with its full text as a title, or wrapped. */
		describe?: 'plain' | 'cut' | 'wrap';
		/** Wide enough for a long label beside its count, within a phone's width. */
		wide?: boolean;
		/** Whether a line is drawn above a row. */
		separated?: (row: Row, index: number) => boolean;
		rowBlocked?: (row: Row) => boolean;
		/** A second line under a row's description. */
		rowNote?: (row: Row) => string;
		/** A line under the rows, such as the version a retry uses. */
		footnote?: string | null;
	} = $props();
</script>

{#if rows}
	<span {title}>
		<DropdownMenu.Root onOpenChange={opened ? (open) => open && opened() : undefined}>
			<DropdownMenu.Trigger class={buttonVariants({ variant: quiet ? 'ghost' : 'default', size: 'sm' })} {disabled} aria-busy={busy} data-testid="rerun-menu"><RotateCcwIcon />{label} <ChevronDownIcon /></DropdownMenu.Trigger>
			<DropdownMenu.Content class={wide ? 'w-[min(25rem,calc(100vw-1rem))] p-1.5' : 'w-80 p-1.5'} align="end">
				{#each rows() as r, i (r.key)}
					{#if separated?.(r, i)}<DropdownMenu.Separator />{/if}
					<DropdownMenu.Item class="items-start gap-3 px-2.5 py-2" disabled={rowBlocked?.(r)} onSelect={() => pick?.(r)}>
						<span class="flex min-w-0 flex-1 flex-col gap-0.5">
							<span class="text-[13px] font-medium">{r.label}</span>
							{#if describe === 'cut'}
								<small class="text-muted-foreground truncate text-[11.5px]" title={r.description}>{r.description}</small>
							{:else if describe === 'wrap'}
								<small class="text-muted-foreground text-[11.5px] leading-snug [overflow-wrap:anywhere]">{r.description}</small>
							{:else}
								<small class="text-muted-foreground text-[11.5px]">{r.description}</small>
							{/if}
							{#if rowNote}<small class="text-muted-foreground text-[11.5px] leading-snug [overflow-wrap:anywhere]" data-testid="rerun-repeats">{rowNote(r)}</small>{/if}
						</span>
						<span class="text-muted-foreground shrink-0 pt-px text-[12px] tabular-nums">{r.count}</span>
					</DropdownMenu.Item>
				{/each}
				{#if footnote}
					<DropdownMenu.Separator />
					<small class="text-muted-foreground block px-2.5 py-1.5 text-[11.5px] leading-snug" data-testid="retry-version">{footnote}</small>
				{/if}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</span>
{:else}
	<Button variant={quiet ? 'ghost' : 'default'} size="sm" onclick={go} {disabled} aria-busy={busy} {title} data-testid="rerun-menu"><RotateCcwIcon />{label}</Button>
{/if}
