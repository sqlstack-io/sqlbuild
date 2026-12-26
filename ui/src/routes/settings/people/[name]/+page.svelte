<script lang="ts">
	import { page } from '$app/state';
	import PersonView from '@sqlstack/dagnet-ui/people-page/person-view.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { usePeople } from '$lib/people';

	usePeople();
	const name = $derived(page.params.name ?? '');
</script>

<AppTopbar title="People" subject="{name} · People" />
<PersonView {name} />
