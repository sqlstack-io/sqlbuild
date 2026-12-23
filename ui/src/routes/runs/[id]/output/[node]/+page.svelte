<script lang="ts">
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { to } from '$lib/paths';
	import NodeOutput from '@sqlstack/dagnet-ui/node-output.svelte';
	import { app } from '$lib/state/app.svelte';

	const host = {
		app,
		get url() {
			return page.url;
		},
		to
	};
</script>

<AppTopbar title="Runs" />

<NodeOutput {host} runId={page.params.id ?? ''} nodeKey={page.params.node ?? ''} />
