<script module lang="ts">
	import type { Component, Snippet } from 'svelte';

	export type NavigationItem<Counts> = {
		label: string;
		href: string;
		icon: Component;
		badge?: { value: (counts: Counts) => number; tone: 'muted' | 'warning' | 'error' | 'live' | 'problems' };
	};
</script>

<script lang="ts" generics="Counts extends object">
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import ActivityIcon from '@lucide/svelte/icons/activity';

	let { groups, path, to, counts, blocked, problemsTone, showGeneral, showStatus, header, account }: {
		groups: { section: string | null; items: NavigationItem<Counts>[]; settings?: boolean }[];
		path: string;
		to: (path: string) => string;
		counts: Counts | null;
		blocked: boolean;
		problemsTone: string;
		showGeneral: boolean;
		showStatus: boolean;
		header: Snippet;
		account: Snippet;
	} = $props();

	/** On Settings and its pages the sidebar swaps to Settings' own nav; Back returns to the app. */
	const inSettings = $derived(/^\/settings(\/|$)/.test(path));
	const mainGroups = $derived(groups.filter((g) => !g.settings));
	const settingsItems = $derived(groups.filter((g) => g.settings).flatMap((g) => g.items));

	const badgeTone: Record<NonNullable<NavigationItem<Counts>['badge']>['tone'], string> = {
		muted: '#707782',
		warning: 'var(--sb-warning)',
		error: 'var(--sb-error)',
		live: 'var(--sb-running)',
		problems: 'var(--sb-warning)'
	};

	function isActive(href: string): boolean {
		// Home and Settings' General page each own only their own address, not the pages under it.
		if (href === '/' || (inSettings && href === '/settings')) return path === href;
		return path === href || path.startsWith(`${href}/`);
	}

	function itemClass(href: string): string {
		return isActive(href)
			? 'bg-[var(--sidebar-accent)] text-foreground font-medium'
			: 'text-[var(--sidebar-foreground)] hover:bg-[var(--sb-hover)] hover:text-foreground';
	}
</script>

<aside class="app-sidebar bg-sidebar flex h-full w-56 shrink-0 flex-col border-r border-[var(--sidebar-border)] px-3 py-4">
	{@render header()}

	{#if inSettings}
		<nav class="sb-nav flex min-h-0 flex-1 flex-col gap-px overflow-y-auto" aria-label="Settings">
			<a href={to('/')} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] text-[var(--sidebar-foreground)] hover:bg-[var(--sb-hover)] hover:text-foreground" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined} data-testid="settings-back">
				<span class="grid w-4 place-items-center opacity-80" aria-hidden="true">←</span>
				Back
			</a>
			<div class="text-muted-foreground px-3 pb-1 pt-4 text-[11.5px] font-medium">Settings</div>
			{#each [...(showGeneral ? [{ label: 'General', href: '/settings', icon: SettingsIcon }] : []), ...settingsItems] as item (item.href)}
				{@const Glyph = item.icon}
				<a href={to(item.href)} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass(item.href)}" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined} aria-current={isActive(item.href) ? 'page' : undefined}>
					<span class="grid w-4 place-items-center opacity-80"><Glyph size={15} /></span>
					{item.label}
				</a>
			{/each}
		</nav>
	{:else}
	<nav class="sb-nav flex min-h-0 flex-1 flex-col gap-px overflow-y-auto">
		{#each mainGroups as group (group.section ?? 'root')}
			{#if group.section}
				<div class="text-muted-foreground px-3 pb-1 pt-4 text-[11.5px] font-medium">{group.section}</div>
			{/if}
			{#each group.items as item (item.href)}
				{@const Glyph = item.icon}
				{@const count = item.badge && counts ? item.badge.value(counts) : 0}
				<a href={to(item.href)} class="relative flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass(item.href)}" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined}>
					<span class="grid w-4 place-items-center opacity-80"><Glyph size={15} /></span>
					{item.label}
					{#if item.badge && count > 0}
						{#if item.badge.tone === 'live'}
							<span class="ml-auto flex items-center gap-1.5 text-[11.5px]" style:color={badgeTone.live}>
								<span class="h-1.5 w-1.5 rounded-full" style:background={badgeTone.live}></span>{count}
							</span>
						{:else}
							<span class="ml-auto text-[11.5px]" style:color={item.badge.tone === 'problems' ? problemsTone : badgeTone[item.badge.tone]}>{count}</span>
						{/if}
					{/if}
				</a>
			{/each}
		{/each}
	</nav>
	{/if}

	<div class="mt-2 flex flex-col gap-px border-t border-[var(--sidebar-border)] pt-2.5">
		{#if showStatus}
			<a href={to('/status')} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass('/status')}" data-testid="nav-status">
				<span class="grid w-4 place-items-center opacity-80"><ActivityIcon size={15} /></span>
				Status
			</a>
		{/if}
		{#if !inSettings && (showGeneral || settingsItems.length)}
		<a href={to(showGeneral ? '/settings' : settingsItems[0].href)} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass('/settings')}" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined}>
			<span class="grid w-4 place-items-center opacity-80"><SettingsIcon size={15} /></span>
			Settings
		</a>
		{/if}
		{@render account()}
	</div>
</aside>

<style>
	.app-sidebar {
		color: var(--foreground);
	}
	:global(.dark) .app-sidebar {
		color: #f1f1ee;
	}
	.sb-nav {
		scrollbar-width: thin;
	}
	.blocked {
		pointer-events: none;
		opacity: 0.45;
	}
</style>
