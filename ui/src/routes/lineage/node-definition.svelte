<script lang="ts">
	import type { CatalogNodeDetail } from '$lib/api';
	import InspectorSection from '@sqlstack/dagnet-ui/inspector-section.svelte';
	import { kindLine } from '$lib/build-area/labels';
	import { outlineSql } from '$lib/sql/outline';

	// The selected node's definition, below its dependencies in Lineage's details panel.
	let { node: d }: { node: CatalogNodeDetail } = $props();
	const sqlOutline = $derived(outlineSql(d.sql?.raw ?? ''));
</script>

<InspectorSection title="Definition">
	<dl class="kv">
		<div><dt>Kind</dt><dd>{kindLine(d)}</dd></div>
		<div><dt>Unique key</dt><dd class="mono">{sqlOutline.config.find((c) => c.key === 'unique_key')?.value ?? '—'}</dd></div>
		<div><dt>Group</dt><dd>{d.group ?? '—'}</dd></div>
		<div><dt>Tags</dt><dd>{d.tags.join(', ') || '—'}</dd></div>
		<div><dt>Build version</dt><dd class="mono" title="Fingerprint of the last build in this location">{d.lastBuild?.fingerprint.slice(0, 12) ?? '—'}</dd></div>
	</dl>
</InspectorSection>
