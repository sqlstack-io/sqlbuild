<script lang="ts">
	import { DEMO } from '$lib/api';
	import { openProblems, stopsRuns } from '$lib/platform/labels';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { appPath, to } from '$lib/paths';
	import logoForDark from '$website/src/assets/logo-dark.png';
	import logoForLight from '$website/src/assets/logo-light.png';
	import { page } from '$app/state';
	import Sidebar from '@sqlstack/dagnet-ui/sidebar.svelte';

	/** While the server can't serve pages, every entry but Status is greyed: it would only show the same outage. */
	let { blocked = false }: { blocked?: boolean } = $props();
	import { visibleNav } from '$lib/nav';
	import { app } from '$lib/state/app.svelte';
	import { signOutFor } from '$lib/platform/sign-out';
	import ScopeSwitcher from './shell/scope-switcher.svelte';

	const visibleGroups = $derived(visibleNav(app.client, app.capabilities, app.location?.target.adapter));
	const signOut = $derived(signOutFor(app.bootstrap));
	/** The running SQLBuild release; `sqb dev` is the only server without sign-in. */
	const toolVersion = $derived.by(() => {
		const version = app.bootstrap?.serverVersion;
		if (!version) return null;
		const where = app.bootstrap?.authMode === 'disabled' ? 'local (sqb dev)' : 'server';
		return { text: `v${version}`, title: `SQLBuild ${version} · ${where}` };
	});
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

</script>

<Sidebar
	groups={visibleGroups}
	path={appPath(page.url.pathname)}
	{to}
	counts={app.navCounts ? { ...app.navCounts, openProblems: problemCount } : null}
	{blocked}
	{problemsTone}
	showGeneral={app.client.supports('serverSettings')}
	showStatus={app.client.supports('readHealth')}
>
	{#snippet header()}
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
	{/snippet}
	{#snippet account()}
		{#if app.user}
			<div class="text-[var(--sidebar-foreground)] flex items-center gap-2 px-2.5 py-1.5 text-[12.5px]">
				<span class="bg-primary grid h-[22px] w-[22px] shrink-0 place-items-center rounded-(--radius) text-[10px] font-semibold text-white">{initials}</span>
				<span class="truncate">{app.user.displayName}{#if app.user.role} · <span class="text-muted-foreground">{app.user.role}</span>{/if}</span>
				{#if signOut?.kind === 'link'}
					<Button variant="ghost" size="sm" class="ml-auto" href={signOut.href}>Sign out</Button>
				{:else if signOut?.kind === 'session' && app.signOut}
					<Button variant="ghost" size="sm" class="ml-auto" onclick={() => app.signOut?.()}>Sign out</Button>
				{/if}
			</div>
		{/if}
	{/snippet}
</Sidebar>
