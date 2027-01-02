<script lang="ts">
	import Topbar from '@sqlstack/dagnet-ui/shell/topbar.svelte';
	import type { Snippet } from 'svelte';
	import type { ConnectionState, PlatformEvent } from '$lib/api';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { app } from '$lib/state/app.svelte';
	import PlatformEventBanner from './shell/platform-event-banner.svelte';
	import HealthBanner from '@sqlstack/dagnet-ui/health-banner.svelte';
	import { health } from '$lib/state/health.svelte';
	import { page } from '$app/state';
	import { to, appPath } from '$lib/paths';
	import WarehouseSyncStatus from './shell/warehouse-sync-status.svelte';
	import { DEMO } from '$lib/api';
	import logoForDark from '$website/src/assets/logo-dark.png';
	import logoForLight from '$website/src/assets/logo-light.png';

	/**
	 * `events` picks the platform problems the banner shows on this page; by default, all of them.
	 * `subject` names what a detail page shows in the browser tab, such as `Run 1a2b3c4d · orders_job`.
	 */
	type Props = { title: string; subject?: string | null; children?: Snippet; events?: (event: PlatformEvent) => boolean };
	let { title, subject, children, events }: Props = $props();

	/** How long a change may wait for the page to read it before the bar says the page is behind. */
	const BEHIND_MS = 5_000;
	/** How far behind the page is: in seconds for the first minute, as the bar says so from five. */
	const behindAge = (ms: number) => (ms < 60_000 ? `${Math.floor(ms / 1000)}s ago` : formatAgo(new Date(Date.now() - ms).toISOString(), Date.now()));

	const connectionTone: Record<ConnectionState, string> = {
		live: 'var(--sb-success)',
		connecting: 'var(--sb-text-faint)',
		reconnecting: 'var(--sb-warning)',
		offline: 'var(--sb-error)'
	};
	const connectionTitle: Record<ConnectionState, string> = {
		live: 'Pages update as things change.',
		connecting: 'Connecting for live updates…',
		reconnecting: 'Lost the live connection; trying again. Pages may be behind.',
		offline: 'Not receiving live updates. Reload to read everything again.'
	};
	const connectionLabel: Record<ConnectionState, string> = {
		live: 'Live',
		connecting: 'Connecting',
		reconnecting: 'Reconnecting',
		offline: 'Offline'
	};

	/** The server's own health decides the label once read: Live, Degraded or Unavailable; Live still says whether updates stream. */
	const healthTone: Record<'degraded' | 'unavailable', string> = { degraded: 'var(--sb-warning)', unavailable: 'var(--sb-error)' };
	const healthLabel: Record<'degraded' | 'unavailable', string> = { degraded: 'Degraded', unavailable: 'Unavailable' };
	const serverState = $derived(health.status === 'degraded' || health.status === 'unavailable' ? health.status : null);
	/** Connected, but something on the page changed and the server has not answered its read again for a while. */
	const behindSince = $derived(!serverState && app.connection === 'live' && app.behindSince !== null && app.now - app.behindSince >= BEHIND_MS ? app.behindSince : null);
	const indicatorTone = $derived(serverState ? healthTone[serverState] : behindSince !== null ? 'var(--sb-warning)' : connectionTone[app.connection]);
	const indicatorLabel = $derived(serverState ? healthLabel[serverState] : behindSince !== null ? 'Behind' : connectionLabel[app.connection]);
	const indicatorTitle = $derived(
		serverState === 'unavailable'
			? (health.outage?.reason ?? 'The server is unavailable.')
			: serverState === 'degraded'
				? health.degraded.map((part) => `${part.name}: ${part.reason ?? 'degraded'}`).join('\n')
				: behindSince !== null
					? `The server is slow to answer: this page shows what it read ${behindAge(app.now - behindSince)}, and catches up when it answers.`
					: connectionTitle[app.connection]
	);

	const snapshot = $derived(app.snapshot);
	/** Live updates dropped: the page may be behind, so it says since when and offers to catch up. */
	const dropped = $derived(!serverState && (app.connection === 'reconnecting' || app.connection === 'offline'));
	// Only context there is: no location before one is selected, and no sync fact before its report says one.
	const where = $derived(app.location ? `${app.location.name} · ${app.location.target.name}` : null);
	// The indicator's title says what is deployed too, as a phone's bar has no room for the version beside it.
	const deployedTitle = $derived(
		snapshot
			? `Version ${snapshot.generation}${snapshot.gitRevision ? `: commit ${snapshot.gitRevision}${snapshot.gitDirty ? ' (with uncommitted changes)' : ''}${snapshot.gitAuthor ? ` by ${snapshot.gitAuthor}` : ''}` : ', not from a git commit'} (snapshot ${snapshot.id}, generation ${snapshot.generation})`
			: 'Nothing deployed to this location yet'
	);
	const indicator = $derived({ tone: indicatorTone, label: indicatorLabel, title: snapshot === undefined ? indicatorTitle : `${indicatorTitle}\n${deployedTitle}`, href: to('/status') });
	const deployed = $derived(snapshot === undefined ? null : { text: snapshot ? `v${snapshot.generation} · ${formatAgo(snapshot.publishedAt, app.now)}` : 'Not deployed', title: deployedTitle });
	const updatedAt = $derived(new Date(app.updatedAt).toISOString());
	const droppedState = $derived(
		dropped
			? {
					updated: { text: `updated ${formatAgo(updatedAt, app.now)}`, title: `Live updates stopped ${formatStamp(updatedAt)}; this page may be behind since.` },
					reconnect: app.connection === 'reconnecting' ? () => app.reconnect() : undefined
				}
			: null
	);
</script>

{#snippet warehouseSync()}<WarehouseSyncStatus />{/snippet}

<Topbar product="SQLBuild" {title} {subject} {where} {indicator} {deployed} dropped={droppedState} whereExtra={app.location && app.warehouseSync ? warehouseSync : undefined} {children}>
	{#snippet narrowMark()}
		<!-- On a phone the demo's sidebar is folded away, so its bar carries the logo that leads back to the website.
		     Below 390px the wordmark would push a page's actions off the bar, such as a paused trigger's Reset to code,
		     so there the link crops to the logo's stacked mark, and below 340px even that would, so it stays in the drawer. -->
		{#if DEMO}
			<a href="https://sqlbuild.com/" title="sqlbuild.com" class="block shrink-0 overflow-hidden max-[390px]:w-4 max-[340px]:hidden" data-testid="demo-home-bar">
				<img src={logoForLight} alt="SQLBuild" class="h-[18px] w-auto max-w-none dark:hidden" />
				<img src={logoForDark} alt="SQLBuild" class="hidden h-[18px] w-auto max-w-none dark:block" />
			</a>
		{/if}
	{/snippet}
</Topbar>
<!-- Status already shows the fault, so the banner there links nowhere. -->
<HealthBanner parts={health.degraded} href={appPath(page.url.pathname) === '/status' ? undefined : to('/status')} />
<PlatformEventBanner only={events} />
