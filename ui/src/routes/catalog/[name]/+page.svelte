<script lang="ts">
	import { page } from '$app/state';
	import NodeView from './node-view.svelte';

	const name = $derived(page.params.name ?? '');
	// One node per mount: going to another node starts the page afresh, but a bare name settling on its node's key
	// keeps the page, so it neither blanks nor reads the node again.
	let shown = $state(page.params.name ?? '');
	let settling: string | null = null;
	$effect.pre(() => {
		if (name !== settling) shown = name;
		settling = null;
	});
</script>

{#key shown}
	<NodeView {name} onsettle={(key) => (settling = key)} />
{/key}
