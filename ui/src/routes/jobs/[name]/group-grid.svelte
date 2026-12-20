<script lang="ts">
	import GroupGrid from '@sqlstack/dagnet-ui/group-grid.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { to } from '$lib/paths';
	import { nodeLabel } from '$lib/operate/labels';

	let { group, members }: { group: string; members: string[] } = $props();
	const RUNS = 14;

	/** The group's last 14 runs, oldest first, each with its member runs by job. */
	const history = createResource(async (client, scope) => {
		const runs = (await client.listRuns(scope, { jobKey: group, limit: 50 })).filter((r) => !r.parentRunId).slice(0, RUNS).reverse();
		const children = await Promise.all(runs.map((r) => client.listRuns(scope, { parentRunId: r.id })));
		return runs.map((run, i) => ({ run, members: new Map(children[i].map((c) => [c.jobKey ?? c.id, c])) }));
	}, ['runs']);
	const readNodes = $derived.by(() => {
		const scope = app.scope;
		return scope ? async (id: string) => (await app.client.getRunDetail(scope, id))?.nodes ?? null : null;
	});
</script>

<GroupGrid {members} history={history.data} now={app.now} {readNodes} {nodeLabel} {to} />
