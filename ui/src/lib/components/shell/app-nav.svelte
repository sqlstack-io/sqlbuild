<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import AppNav from '@sqlstack/dagnet-ui/shell/app-nav.svelte';
	import { navDrawer } from '@sqlstack/dagnet-ui/shell/nav-drawer.svelte';
	import AppSidebar from '../app-sidebar.svelte';

	/** SQLBuild's sidebar beside the page, or in the drawer on a phone, which closes when a link navigates. */
	let { blocked = false }: { blocked?: boolean } = $props();
	afterNavigate(() => (navDrawer.open = false));
</script>

<AppNav>
	{#snippet sidebar()}<AppSidebar {blocked} />{/snippet}
</AppNav>
