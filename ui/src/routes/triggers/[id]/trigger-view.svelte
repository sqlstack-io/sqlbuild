<script lang="ts">
	import { setInUiExplanation } from '@sqlstack/dagnet-ui/triggers';
	import ResumeDialog from '@sqlstack/dagnet-ui/resume-dialog.svelte';
	import { TriggerChanges, changePending, needsResumeChoice, readsReplaceChoices, shownState, type ChangeSender } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
	import Toast from '@sqlstack/ui-kit/toast.svelte';
	import TriggerDetail from '@sqlstack/dagnet-ui/trigger-detail.svelte';
	import { to } from '$lib/paths';
	import type { TriggerState } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { triggerKindHelp, triggerKindLabel } from '$lib/operate/labels';
	import SensorPanel from './sensor-panel.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';

	let { id }: { id: string } = $props();

	const res = createResource((client, scope) => client.getTrigger(scope, id), ['triggers', 'ticks', 'runs']);
	// The trigger as listed draws the page at once; its ticks, history and sensor state follow from the full read, so a
	// slow one of those never leaves the page blank.
	const listed = createResource((client, scope) => client.listTriggers(scope), ['triggers', 'ticks', 'runs']);
	const listedOne = $derived(listed.data?.find((x) => x.id === id) ?? null);
	// As chosen here, before the server's answer or a fresh read shows it.
	const full = $derived(res.data ? { ...res.data, state: shownState(res.data) } : null);
	const t = $derived(res.data === null ? null : (full ?? (listedOne ? { ...listedOne, state: shownState(listedOne) } : null)));
	readsReplaceChoices(res, () => (res.data ? [res.data] : []));
	// Only while the page draws from the list: once the full read shows, its own next read replaces the choice.
	readsReplaceChoices(listed, () => (full ? [] : (listed.data ?? [])));
	const isSchedule = $derived(t?.type === 'schedule');

	let reason = $state('');
	// Turning on a paused sensor with events waiting asks what to do with them: first from what the page read, or when
	// the server says so because they arrived since.
	const changes = new TriggerChanges(() => res.refresh());
	const paused = $derived(full?.sensor?.paused ?? null);
	const asks = $derived(needsResumeChoice(paused));
	const cleared = () => (reason = '');
	// A sensor's changes wait for its full read, which says whether turning it on must ask about missed events first.
	const waiting = $derived(!isSchedule && !full);
	const held = $derived(changes.busy || waiting);
	const switchTitle = $derived.by(() => {
		if (!app.can('trigger.toggle')) return app.refusal("You don't have permission to pause or turn on schedules and sensors (trigger.toggle)");
		if (waiting) return res.error ? "Couldn't read the sensor's state, so it can't be turned on or off yet" : "Reading the sensor's state";
		return t?.state === 'running' ? 'Pause: stop starting runs' : 'Turn on';
	});

	function change(action: string, send: ChangeSender, state: TriggerState) {
		const turnsOn = state === 'running';
		const pending = { action, send, shows: { ids: [id], state }, done: cleared };
		if (turnsOn && asks && t && paused) changes.ask(pending, [{ id, name: t.name, backlog: paused.backlog }]);
		else void changes.make(pending);
	}
	function setState(state: TriggerState) {
		const scope = app.scope;
		if (!scope) return;
		const why = reason.trim() || null;
		change('Turn on', (resume) => app.client.setTriggerStates(scope, [id], state, why, resume), state);
	}
	function resetDefault() {
		const scope = app.scope;
		if (!scope || !t) return;
		change('Reset to code', (resume) => app.client.resetTriggerToDefault(scope, id, resume?.[id]), t.defaultState);
	}
</script>

<AppTopbar title="Triggers" subject={t ? `${t.name} · Trigger` : 'Trigger'}>
	{#if t}
		{#if t.state !== t.defaultState}
			<GatedButton size="bar" requires="trigger.toggle" busy={held} onclick={resetDefault}>Reset to code ({t.defaultState === 'running' ? 'on' : 'paused'})</GatedButton>
		{/if}
	{/if}
</AppTopbar>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="head">
		<a href={to(`/triggers`)} class="back">← Schedules and sensors</a>
		{#if t}<span class="font-display text-[17px] font-semibold">{t.name}</span>{/if}
		{#if t}
			<span title={switchTitle}>
				<button
					class="sb-toggle"
					class:on={t.state === 'running'}
					disabled={!app.can('trigger.toggle') || waiting}
					aria-busy={changePending(id) || (waiting && !res.error)}
					onclick={() => setState(t!.state === 'running' ? 'paused' : 'running')}
					aria-label="{t.state === 'running' ? 'Pause' : 'Turn on'} {t.name}"
				></button>
			</span>
			<span class="sb-status" style:--tone={t.state === 'running' ? 'var(--sb-success)' : 'var(--sb-text-faint)'}><span></span>{t.state === 'running' ? 'on' : 'paused'}</span>
			{#if t.state !== t.defaultState}<span class="faint" title={setInUiExplanation(t)}>Set in UI</span>{/if}
			<span class="faint" title={triggerKindHelp[t.kind]}>· {triggerKindLabel[t.kind]} · {t.cadence}</span>
			{#if app.can('trigger.toggle')}<input class="reason" bind:value={reason} placeholder="Why? (saved in the history)" aria-label="Reason for the change" />{/if}
		{/if}
	</div>
	{#if res.error}<div class="msg err">Couldn't load this: {res.error}</div>{:else if res.data === null}<div class="msg">No schedule or sensor <code>{id}</code> in {app.location?.name}.</div>{/if}
	<Toast message={changes.error && `Nothing changed: ${changes.error}`} onclose={() => (changes.error = null)} />
	{#if changes.choosing}
		<ResumeDialog
			open
			now={app.now}
			sensors={changes.choosing.sensors}
			pausedAt={paused?.pausedAt}
			onResume={paused?.onResume}
			canSkip={paused?.canSkip ?? app.can('sensor.reset_cursor')}
			action={changes.choosing.action}
			busy={changes.busy}
			error={changes.choiceError}
			onconfirm={(choice) => changes.resume(choice)}
			onclose={() => changes.close()}
		/>
	{/if}

	{#if t}
		<TriggerDetail trigger={t} {full} loading={!full && !res.error} now={app.now} {to} kindHelp={triggerKindHelp[t.kind]} kindLabel={triggerKindLabel[t.kind]}>
			{#snippet sensor(trigger)}
				<SensorPanel {trigger} onchange={res.refresh} />
			{/snippet}
			{#snippet code(declaration)}
				<CodePreview file="{declaration.sourceFile}:{declaration.line}" code={declaration.code} language="text" maxLines={20} />
			{/snippet}
		</TriggerDetail>
	{:else if res.data === undefined && !res.error}
		<div class="msg"><Loading /></div>
	{/if}
</div>

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 12px 24px;
		border-bottom: 1px solid var(--border);
		font-size: 12.5px;
	}
	.back {
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.reason {
		width: 200px;
		height: 28px;
		margin-left: auto;
		padding: 0 9px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--background);
		font-size: 12.5px;
	}
	.faint {
		color: var(--muted-foreground);
	}
	.msg {
		padding: 14px 24px;
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.err {
		color: var(--sb-error);
	}
	code {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	a {
		color: var(--primary);
	}
	@media (max-width: 1023px) {
		.head {
			flex-wrap: wrap;
			gap: 6px 12px;
			padding: 10px 16px;
		}
		.back {
			flex-basis: 100%;
		}
	}
</style>
