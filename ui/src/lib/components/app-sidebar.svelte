<script lang="ts">
	import { DEMO } from '$lib/api';
	import { openProblems, stopsRuns } from '$lib/platform/labels';
	import Button from '$lib/components/ui/button/button.svelte';
	import { appPath, to } from '$lib/paths';
	import logoForDark from '$website/src/assets/logo-dark.png';
	import logoForLight from '$website/src/assets/logo-light.png';
	import { page } from '$app/state';
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import ActivityIcon from '@lucide/svelte/icons/activity';

	/** While the server can't serve pages, every entry but Status is greyed: it would only show the same outage. */
	let { blocked = false }: { blocked?: boolean } = $props();
	import { visibleNav, type NavBadge } from '$lib/nav';
	import { app } from '$lib/state/app.svelte';
	import { signOutFor } from '$lib/platform/sign-out';
	import ScopeSwitcher from './shell/scope-switcher.svelte';

	const visibleGroups = $derived(visibleNav(app.client, app.capabilities, app.location?.target.adapter));
	/** On Settings and its pages the sidebar swaps to Settings' own nav; Back returns to the app. */
	const inSettings = $derived(/^\/settings(\/|$)/.test(appPath(page.url.pathname)));
	const mainGroups = $derived(visibleGroups.filter((g) => !g.settings));
	const settingsItems = $derived(visibleGroups.filter((g) => g.settings).flatMap((g) => g.items));
	const signOut = $derived(signOutFor(app.bootstrap));
	/** The running SQLBuild release; `sqb dev` is the only server without sign-in. */
	const toolVersion = $derived.by(() => {
		const version = app.bootstrap?.serverVersion;
		if (!version) return null;
		const where = app.bootstrap?.authMode === 'disabled' ? 'local (sqb dev)' : 'server';
		return { text: `v${version}`, title: `SQLBuild ${version} · ${where}` };
	});

	const badgeTone: Record<NavBadge['tone'], string> = {
		muted: '#707782',
		warning: 'var(--sb-warning)',
		error: 'var(--sb-error)',
		live: 'var(--sb-running)',
		problems: 'var(--sb-warning)'
	};
	/** Open problems as the banner counts them, from what the shell already holds. */
	const problemCount = $derived(openProblems(app.platformEvents, () => true).count);
	/** The Locations badge's tone, by the banner's rule: red only when a problem stops runs. */
	const problemsTone = $derived(app.platformEvents.some((e) => e.active && stopsRuns(e)) ? 'var(--sb-error)' : 'var(--sb-warning)');

	const initials = $derived(
		(app.user?.displayName ?? '?')
			.split(/\s+/)
			.map((part) => part[0])
			.join('')
			.slice(0, 2)
			.toUpperCase()
	);

	function isActive(href: string): boolean {
		const path = appPath(page.url.pathname);
		// Home and Settings' General page each own only their own address, not the pages under it.
		if (href === '/' || (inSettings && href === '/settings')) return path === href;
		// Check access is part of People: it opens from there and leads back to it.
		if (href === '/settings/people' && path.startsWith('/settings/check-access')) return true;
		return path === href || path.startsWith(`${href}/`);
	}

	function itemClass(href: string): string {
		return isActive(href)
			? 'bg-[var(--sidebar-accent)] text-foreground font-medium'
			: 'text-[var(--sidebar-foreground)] hover:bg-[var(--sb-hover)] hover:text-foreground';
	}
</script>

<aside class="app-sidebar bg-sidebar flex h-full w-56 shrink-0 flex-col border-r border-[var(--sidebar-border)] px-3 py-4">
	<div class="flex items-center gap-2 px-2 pb-4">
		{#snippet logo()}
			<img src={logoForLight} alt="SQLBuild" class="h-6 w-auto dark:hidden" />
			<img src={logoForDark} alt="SQLBuild" class="hidden h-6 w-auto dark:block" />
		{/snippet}
		<span class="grid">
			<!-- The published demo sits on sqlbuild.com, so its logo leads back to the website. -->
			{#if DEMO}<a href="https://sqlbuild.com/" title="sqlbuild.com" class="grid" data-testid="demo-home">{@render logo()}</a>{:else}{@render logo()}{/if}
			<a href="https://sqlstack.io" target="_blank" rel="noreferrer" class="ms-[34%] whitespace-nowrap font-display text-[11px] leading-[14px] font-medium text-[var(--sb-text-faint)] no-underline hover:text-foreground hover:underline" data-testid="by-sqlstack">by SQLStack</a>
		</span>
		{#if toolVersion}
			<!-- SQLBuild's own release, faint and in mono, unlike the deploy version the top bar shows. -->
			<span class="ml-auto self-start pt-1 font-mono text-[10px] tracking-wide text-[var(--sb-text-faint)]" title={toolVersion.title} data-testid="tool-version">{toolVersion.text}</span>
		{/if}
	</div>

	<ScopeSwitcher />

	{#if inSettings}
		<nav class="sb-nav flex min-h-0 flex-1 flex-col gap-px overflow-y-auto" aria-label="Settings">
			<a href={to('/')} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] text-[var(--sidebar-foreground)] hover:bg-[var(--sb-hover)] hover:text-foreground" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined} data-testid="settings-back">
				<span class="grid w-4 place-items-center opacity-80" aria-hidden="true">←</span>
				Back
			</a>
			<div class="text-muted-foreground px-3 pb-1 pt-4 text-[11.5px] font-medium">Settings</div>
			{#each [...(app.client.supports('serverSettings') ? [{ label: 'General', href: '/settings', icon: SettingsIcon }] : []), ...settingsItems] as item (item.href)}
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
				{@const count = item.badge && app.navCounts ? item.badge.value({ ...app.navCounts, openProblems: problemCount }) : 0}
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
		{#if app.client.supports('readHealth')}
			<a href={to('/status')} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass('/status')}" data-testid="nav-status">
				<span class="grid w-4 place-items-center opacity-80"><ActivityIcon size={15} /></span>
				Status
			</a>
		{/if}
		{#if !inSettings && (app.client.supports('serverSettings') || settingsItems.length)}
		<a href={to(app.client.supports('serverSettings') ? '/settings' : settingsItems[0].href)} class="flex items-center gap-2.5 rounded-md px-3 py-[7px] text-[13px] {itemClass('/settings')}" class:blocked aria-disabled={blocked || undefined} tabindex={blocked ? -1 : undefined}>
			<span class="grid w-4 place-items-center opacity-80"><SettingsIcon size={15} /></span>
			Settings
		</a>
		{/if}
		{#if app.user}
			<div class="text-[var(--sidebar-foreground)] flex items-center gap-2 px-2.5 py-1.5 text-[12.5px]">
				<span class="bg-primary grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[2px] text-[10px] font-semibold text-white">{initials}</span>
				<span class="truncate">{app.user.displayName}{#if app.user.role} · <span class="text-muted-foreground">{app.user.role}</span>{/if}</span>
				{#if signOut?.kind === 'link'}
					<Button variant="ghost" size="sm" class="ml-auto" href={signOut.href}>Sign out</Button>
				{:else if signOut?.kind === 'session' && app.signOut}
					<Button variant="ghost" size="sm" class="ml-auto" onclick={() => app.signOut?.()}>Sign out</Button>
				{/if}
			</div>
		{/if}
	</div>
</aside>

<style>
	.app-sidebar {
		color: var(--foreground);
		box-shadow: 8px 0 30px rgba(15, 17, 20, 0.05);
	}
	:global(.dark) .app-sidebar {
		color: #f1f1ee;
		box-shadow: none;
	}
	.sb-nav {
		scrollbar-width: thin;
	}
	.blocked {
		pointer-events: none;
		opacity: 0.45;
	}
</style>
