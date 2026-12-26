<script lang="ts">
	import JobList from '@sqlstack/dagnet-ui/job-list.svelte';
	import { toggleTrigger } from './toggle-trigger';
	import { openRow, to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { TriggerChanges, readsReplaceChoices } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
	import Toast from '@sqlstack/ui-kit/toast.svelte';
	const jobs = createResource((client, scope) => client.listJobs(scope), ['jobs', 'runs', 'snapshot']);
	const triggers = createResource((client, scope) => client.listTriggers(scope), ['triggers', 'ticks']);
	readsReplaceChoices(triggers, () => triggers.data ?? []);
	const changes = new TriggerChanges(() => triggers.refresh());
</script>

<AppTopbar title="Jobs">
	<RefreshButton onclick={() => (jobs.refresh(), triggers.refresh())} />
</AppTopbar>

<Toast message={changes.error && `Nothing changed: ${changes.error}`} onclose={() => (changes.error = null)} />

{#if changes.choosing}
	<!-- Loaded when a sensor asks, so the page doesn't carry the dialog's code. -->
	{#await import('@sqlstack/dagnet-ui/resume-dialog.svelte') then { default: ResumeDialog }}
	<ResumeDialog
		open
		now={app.now}
		sensors={changes.choosing.sensors}
		canSkip={app.can('sensor.reset_cursor')}
		action={changes.choosing.action}
		busy={changes.busy}
		error={changes.choiceError}
		onconfirm={(choice) => changes.resume(choice)}
		onclose={() => changes.close()}
	/>
	{:catch e}
		<p class="px-4 py-2 text-sm text-destructive" role="alert">Couldn't open the question about missed events: {e instanceof Error ? e.message : e}. Reload the page.</p>
	{/await}
{/if}
<JobList
	{jobs}
	{triggers}
	{to}
	{openRow}
	now={app.now}
	canToggle={app.can('trigger.toggle')}
	refusal={app.refusal("You don't have permission to pause or turn on schedules and sensors (trigger.toggle)")}
	toggle={(trigger) => toggleTrigger(changes, trigger)}
/>
