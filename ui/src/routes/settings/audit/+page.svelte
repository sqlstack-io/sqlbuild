<script lang="ts">
	import AuditLog from '@sqlstack/dagnet-ui/audit-log.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import NoAccess from '@sqlstack/dagnet-ui/no-access.svelte';
	import { page } from '$app/state';
	import CopyButton from '@sqlstack/dagnet-ui/copy-button.svelte';
	import type { AuditOutcome } from '$lib/api';
	import { auditActionLabel } from '$lib/platform/permission-catalog';
	import { formatAssignmentScope } from '$lib/platform/labels';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';

	let actor = $state(page.url.searchParams.get('actor') ?? '');
	let action = $state('');
	let outcome = $state<AuditOutcome | 'any'>('any');
	let evidenceOnly = $state(false);

	const entries = createResource((client) => {
		const query = { actor: actor || undefined, action: action || undefined, outcome: outcome === 'any' ? undefined : outcome, evidenceOnly, limit: 500 };
		return app.can('audit.view') ? client.listAuditEntries(query) : Promise.resolve([]);
	});
	// Unfiltered once, for the actor list.
	const everyone = createResource((client) => (app.can('audit.view') ? client.listAuditEntries({ limit: 500 }) : Promise.resolve([])));

	const locations = $derived(app.bootstrap?.locations ?? []);
</script>

<AppTopbar title="Audit log">
	<RefreshButton
		onclick={() => {
			entries.refresh();
			everyone.refresh();
		}}
	/>
</AppTopbar>

{#if !app.can('audit.view')}
	<NoAccess what="the audit log" requires="audit.view" label={auditActionLabel} />
{:else}
	<AuditLog {entries} {everyone} bind:actor bind:action bind:outcome bind:evidenceOnly now={app.now} {auditActionLabel} scopeLabel={(scope) => formatAssignmentScope(scope, locations)}>
		{#snippet copyDecision(id)}<CopyButton value={id} label="Copy decision ID" />{/snippet}
	</AuditLog>
{/if}
