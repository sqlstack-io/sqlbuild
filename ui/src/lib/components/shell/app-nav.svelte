<script lang="ts">
	import AppSidebar from '../app-sidebar.svelte';
	import NavDrawer from './nav-drawer.svelte';
	import { navDrawer } from '@sqlstack/dagnet-ui/shell/nav-drawer.svelte';

	/** The sidebar beside the page from 48rem (768 px), Tailwind's `md`; below that, a drawer the page header's menu button opens. */
	let { blocked = false }: { blocked?: boolean } = $props();
</script>

{#if navDrawer.narrow}<NavDrawer {blocked} />{:else}<AppSidebar {blocked} />{/if}
