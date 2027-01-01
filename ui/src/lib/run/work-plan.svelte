<script lang="ts">
	// A clone or janitor job's plan, drawn by dagnet-ui's view with this app's catalog folders, links and action names.
	import WorkPlanView from '@sqlstack/dagnet-ui/work-plan.svelte';
	import { folderOf } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
	import type { WorkPlan } from '$lib/api';
	import { plannedActionLabel } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';

	type Props = {
		command: 'clone' | 'janitor';
		/** The plan, or null while it is asked for or when it can't be. */
		work: WorkPlan | null;
		planning: boolean;
		/** The plan failed; the page shows why, and this offers to plan again. */
		failed: boolean;
		/** The permission previewing needs, when the person lacks it. */
		missing: string | null;
		onreplan: () => void;
	};
	let props: Props = $props();

	const nameOf = (key: string) => key.slice(key.indexOf(':') + 1);
	const catalog = useCatalogNodes();
	/**
	 * Each catalog node's folder, by the key a clone plan names it with: a function as `function:<name>`. Read from the
	 * listing, not the node states, so a state change during a run doesn't regroup the plan.
	 */
	const folders = $derived.by(() => {
		const out = new Map<string, string>();
		for (const c of catalog.listing ?? []) out.set(c.kind === 'udf' || c.kind === 'table_fn' ? `function:${nameOf(c.key)}` : c.key, folderOf(c));
		return out;
	});
	// A catalog key without its kind, as some listings give, is found by the plan's bare name.
	const folderOfNode = (key: string) => folders.get(key) ?? folders.get(nameOf(key)) ?? '';
</script>

<WorkPlanView {...props} {folderOfNode} {plannedActionLabel} nodeHref={(key) => to(`/catalog/${key}`)} />
