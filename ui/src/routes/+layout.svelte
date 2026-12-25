<script lang="ts">
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import './layout.css';
	import { onMount } from 'svelte';
	import { page, updated } from '$app/state';
	import { beforeNavigate, onNavigate } from '$app/navigation';
	import AppNav from '$lib/components/shell/app-nav.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { pageAvailable, pageLabel } from '$lib/nav';
	import OutagePanel from '@sqlstack/dagnet-ui/outage-panel.svelte';
	import { health } from '$lib/state/health.svelte';
	import { SERVER_DOCS } from '$lib/boot-failure';
	import { app } from '$lib/state/app.svelte';
	import { useAppHosts } from '$lib/app-hosts';
	import { appPath } from '$lib/paths';
	import { DEMO } from '$lib/api';
	import favicon from '$website/public/favicon.png';

	let { children } = $props();

	const path = $derived(appPath(page.url.pathname));
	const signingIn = $derived(path === '/login');
	/** Status is public: it shows without a session, and through an outage. */
	const statusPage = $derived(path === '/status');
	/** Nothing that reads the control database works: every page but Status says why and waits. */
	const blocked = $derived(health.outage !== null || app.bootWaiting);

	useAppHosts();

	onMount(() => {
		if (!signingIn) void app.start();
	});

	// After a new build is published, this tab's code points at files that build replaced, so the
	// next page opens with a full load rather than drawing unstyled first. A change within the same
	// page, such as a filter written to the URL, needs no new files and stays in place.
	beforeNavigate(({ willUnload, from, to }) => {
		if (!updated.current || willUnload || !to?.url || to.route.id === from?.route.id) return;
		location.href = to.url.href;
	});

	// A page's stylesheet can still be loading when its code is ready: the router asks the bundler's loader
	// for a page twice, and the loader waits for a stylesheet only the first time it asks for it. The new
	// page then waits for it here, rather than drawing unstyled and drawing again when it lands. A disabled
	// stylesheet never gets a sheet, so it is skipped, and the wait gives up after 3 s on anything else.
	// Reading a style then applies the sheet to the page leaving, so the new page mounts with nothing of
	// the sheet's still to apply.
	onNavigate(async () => {
		const loading = [...document.querySelectorAll<HTMLLinkElement>('link[rel="stylesheet"]')].filter((link) => !link.sheet && !link.disabled);
		if (!loading.length) return;
		const landed = loading.map((link) => new Promise((done) => (link.addEventListener('load', done, { once: true }), link.addEventListener('error', done, { once: true }))));
		await Promise.race([Promise.all(landed), new Promise((done) => setTimeout(done, 3_000))]);
		void getComputedStyle(document.body).color;
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

{#if signingIn}
	{@render children()}
{:else if blocked || (statusPage && !app.scope)}
	<div class="flex h-screen overflow-hidden">
		<AppNav {blocked} />
		<div class="flex min-w-0 flex-1 flex-col">
			{#if statusPage}
				{@render children()}
			{:else}
				<AppTopbar title={pageLabel(path)} />
				<OutagePanel {health} now={app.now} page={pageLabel(path)} />
			{/if}
		</div>
	</div>
{:else if app.bootError}
	<div class="grid h-screen place-items-center p-8">
		<div class="max-w-md text-center">
			<h1 class="text-[15px] font-semibold">{app.bootError.title}</h1>
			<p class="text-muted-foreground mt-2 text-[13px]">{app.bootError.detail}</p>
			{#if app.bootError.configuration}
				<a class="link mt-4 inline-block text-[13px]" href={SERVER_DOCS} target="_blank" rel="noreferrer">Set up sign-in</a>
			{:else}
				<Button class="mt-4" onclick={() => location.reload()}>Retry</Button>
			{/if}
		</div>
	</div>
{:else if app.bootstrap && app.bootstrap.locations.length === 0}
	<div class="grid h-screen place-items-center p-8">
		<div class="max-w-md text-center">
			<h1 class="text-[15px] font-semibold">No locations to show</h1>
			<p class="text-muted-foreground mt-2 text-[13px]">Nothing deployed, or no access. Ask an administrator.</p>
		</div>
	</div>
{:else if !app.scope}
	<div class="grid h-screen place-items-center"><div class="w-60"><Loading /></div></div>
{:else}
	{#if DEMO}
		<div class="bg-primary fixed inset-x-0 top-0 z-50 h-8 truncate px-4 text-center text-[12.5px] leading-8 text-white">
			<!-- Phones show the first sentence only, so it isn't cut off. -->
			A read-only demo: DuckShop recorded on <code>sqb dev</code>. <span class="max-md:hidden">Run <code>sqb dev</code> in your own project to start runs and change settings.</span>
		</div>
	{/if}
	<div class="flex overflow-hidden {DEMO ? 'mt-8 h-[calc(100vh-2rem)]' : 'h-screen'}">
		<AppNav />
		<div class="flex min-w-0 flex-1 flex-col">
			{#if pageAvailable(app.client, appPath(page.url.pathname))}
				{@render children()}
			{:else}
				<AppTopbar title="Not available" />
				<div class="text-muted-foreground grid flex-1 place-items-center p-8 text-center text-[13px]">
					<div>
						<h1 class="text-foreground text-[15px] font-semibold">Not available on this server yet</h1>
						<p class="mt-2">Not on this server version.</p>
					</div>
				</div>
			{/if}
		</div>
	</div>
{/if}
