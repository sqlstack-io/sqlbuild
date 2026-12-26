<script lang="ts">
	import PeopleView from '@sqlstack/dagnet-ui/people-page/people-view.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { usePeople } from '$lib/people';

	usePeople();
</script>

<AppTopbar title="People" />
<PeopleView />
