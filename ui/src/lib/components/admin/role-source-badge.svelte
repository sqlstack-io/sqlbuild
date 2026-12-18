<script lang="ts">
	import type { RoleDefinition } from '$lib/api';
	import { roleSourceLabel } from '$lib/platform/access';

	let { role }: { role: Pick<RoleDefinition, 'source'> } = $props();
</script>

<span class="badge {role.source}">{roleSourceLabel[role.source]}</span>

<style>
	.badge {
		display: inline-flex;
		margin-right: 6px;
		padding: 1px 6px;
		border-radius: var(--radius);
		background: var(--sb-hover);
		color: var(--muted-foreground);
		font-size: 11.5px;
		white-space: nowrap;
	}
	.badge.project {
		background: color-mix(in srgb, var(--primary) 10%, transparent);
		color: var(--foreground);
	}
</style>
