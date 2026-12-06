<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { MediaQuery } from 'svelte/reactivity';
	import AppSidebar from '../app-sidebar.svelte';
	import { navDrawer } from '$lib/state/nav-drawer.svelte';

	/** The sidebar beside the page from 48rem (768 px), Tailwind's `md`; below that, a drawer the page header's menu button opens. */
	let { blocked = false }: { blocked?: boolean } = $props();

	const wide = new MediaQuery('min-width: 48rem');
	let dialog = $state<HTMLDialogElement>();

	// A modal dialog moves focus into itself, keeps the page behind it inert, closes on Escape and, on closing,
	// gives focus back to the menu button that opened it.
	$effect(() => {
		if (!dialog) return;
		if (navDrawer.open && !dialog.open) dialog.showModal();
		if (!navDrawer.open && dialog.open) dialog.close();
	});
	// Widening the window past the breakpoint puts the sidebar back beside the page.
	$effect(() => {
		if (wide.current) navDrawer.open = false;
	});
	afterNavigate(() => (navDrawer.open = false));
</script>

<div class="hidden h-full md:flex"><AppSidebar {blocked} /></div>
{#if !wide.current}
	<!-- A tap on the backdrop lands on the dialog itself, outside the sidebar inside it. -->
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
	<dialog
		bind:this={dialog}
		id="nav-drawer"
		class="nav-drawer"
		aria-label="Navigation"
		data-testid="nav-drawer"
		onclose={() => (navDrawer.open = false)}
		onclick={(e) => e.target === dialog && (navDrawer.open = false)}
	>
		{#if navDrawer.open}<AppSidebar {blocked} />{/if}
	</dialog>
{/if}

<style>
	.nav-drawer {
		margin: 0;
		padding: 0;
		height: 100%;
		max-height: none;
		border: none;
		background: transparent;
	}
	.nav-drawer::backdrop {
		background: rgb(0 0 0 / 0.35);
	}
</style>
