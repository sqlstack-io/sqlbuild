<script lang="ts">
	import Status from '@sqlstack/dagnet-ui/status.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { app } from '$lib/state/app.svelte';
	import { health } from '$lib/state/health.svelte';
</script>

<AppTopbar title="Status" />
<Status {health} now={app.now} />
