<script lang="ts">
	import TriggerList from '@sqlstack/dagnet-ui/trigger-list.svelte';
	import { readsReplaceChoices, type ChangeSender } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
	import type { TriggerState } from '@sqlstack/dagnet-ui/triggers';
	import { openRow, to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { triggerKindHelp, triggerKindLabel } from '$lib/operate/labels';

	const triggers = createResource((client, scope) => client.listTriggers(scope), ['triggers', 'ticks', 'runs']);
	readsReplaceChoices(triggers, () => triggers.data ?? []);

	// Capture the scope on click, even if the change must wait for another request or a resume choice.
	function setStates(ids: string[], state: TriggerState, why: string | null): ChangeSender | null {
		const scope = app.scope;
		return scope ? (resume, only = ids) => app.client.setTriggerStates(scope, only, state, why, resume) : null;
	}

	function resetDefault(id: string): ChangeSender | null {
		const scope = app.scope;
		return scope ? (resume) => app.client.resetTriggerToDefault(scope, id, resume?.[id]) : null;
	}
</script>

<AppTopbar title="Triggers">
	<RefreshButton onclick={() => triggers.refresh()} />
</AppTopbar>

<TriggerList
	{triggers}
	{openRow}
	{to}
	now={app.now}
	canToggle={app.can('trigger.toggle')}
	canSkip={app.can('sensor.reset_cursor')}
	{triggerKindHelp}
	{triggerKindLabel}
	{setStates}
	{resetDefault}
/>
