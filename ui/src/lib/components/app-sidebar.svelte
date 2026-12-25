<script lang="ts">
	import { DEMO } from '$lib/api';
	import { openProblems, stopsRuns } from '$lib/platform/labels';
	import AccountLine from '@sqlstack/dagnet-ui/shell/account-line.svelte';
	import ProductMark from '@sqlstack/dagnet-ui/shell/product-mark.svelte';
	import ScopeSwitcher from '@sqlstack/dagnet-ui/shell/scope-switcher.svelte';
	import { targetWords } from '$lib/platform/labels';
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

	const scope = (location: { id: string; name: string; target: Parameters<typeof targetWords>[0] }) => ({ id: location.id, name: location.name, detail: targetWords(location.target) });
	const locations = $derived(app.bootstrap?.locations ?? []);
	/** Each location's line adds its deployed version, once read. */
	const versionNote = (id: string) => {
		const snapshot = locations.find((l) => l.id === id)?.snapshot;
		return snapshot === undefined ? '' : snapshot ? ` · version ${snapshot.generation}` : ' · nothing deployed';
	};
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
		<!-- The published demo sits on sqlbuild.com, so its logo leads back to the website. -->
		<ProductMark product="SQLBuild" logo={{ light: logoForLight, dark: logoForDark }} version={toolVersion} home={DEMO ? { href: 'https://sqlbuild.com/', title: 'sqlbuild.com' } : null} />
		<ScopeSwitcher current={app.location ? scope(app.location) : null} choices={locations.map(scope)} note={(choice) => versionNote(choice.id)} onchoose={(id) => app.selectLocation(id)} />
	{/snippet}
	{#snippet account()}
		{#if app.user}
			<AccountLine name={app.user.displayName} role={app.user.role} signOut={signOut?.kind === 'link' ? { href: signOut.href } : signOut?.kind === 'session' && app.signOut ? { end: () => app.signOut?.() } : null} />
		{/if}
	{/snippet}
</Sidebar>
