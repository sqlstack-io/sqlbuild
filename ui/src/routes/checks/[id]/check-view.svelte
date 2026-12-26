<script lang="ts">
	import { goto } from '$app/navigation';
	import LockIcon from '@lucide/svelte/icons/lock';
	import PlayIcon from '@lucide/svelte/icons/play';
	import CheckView from '@sqlstack/dagnet-ui/check-page/check-view.svelte';
	import { checkValue, kindLabel, outcomeOf } from '@sqlstack/dagnet-ui/checks';
	import Panel from '@sqlstack/ui-kit/panel.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import type { CheckSql } from '$lib/api';
	import { attachmentLabel, evaluationModeHelp, evaluationModeLabel, runScopePhaseHelp, runScopePhaseLabel, shortRunId, thresholdLabel } from '$lib/build-area/labels';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { to } from '$lib/paths';
	import { errorMessage } from '$lib/platform/labels';
	import { planHref, selectorOf } from '$lib/run/command';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';

	// A check's page: dagnet-ui's check view, over what the location reads of it, with the SQL that ran.
	let { id }: { id: string } = $props();

	const res = createResource((client, scope) => client.getCheck(scope, id), ['checks', 'runs', 'node_status']);
	const c = $derived(res.data ?? null);

	let sql = $state<CheckSql | null>(null);
	let sqlBusy = $state(false);
	let sqlError = $state<string | null>(null);

	async function showSql() {
		const scope = app.scope;
		if (!scope) return;
		sqlBusy = true;
		sqlError = null;
		try {
			sql = await app.client.getCheckSql(scope, id);
		} catch (error) {
			sqlError = errorMessage(error);
		} finally {
			sqlBusy = false;
		}
	}

	const sqbRun = (runId: string) => ({ label: `sqb run ${shortRunId(runId)}`, title: `The sqb run that evaluated it: ${runId}`, href: null });
	const evidence = $derived(
		app.client.supports('getCheckEvidence')
			? {
					refusal: app.can('view.evidence') ? null : 'Requires view.evidence',
					load: (resultId: string) => {
						const scope = app.scope;
						return scope ? app.client.getCheckEvidence(scope, id, resultId) : Promise.reject(new Error('No location is selected.'));
					}
				}
			: null
	);
</script>

<AppTopbar title="Checks" subject="{c?.name ?? id} · Check">
	{#if c && app.client.supports('launchAdhocRun')}
		<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref(c?.node ? [selectorOf(c.node)] : [], 'audit')))}><PlayIcon class="size-3.5 fill-current stroke-none" />Run check</GatedButton>
	{/if}
</AppTopbar>

<CheckView
	{id}
	name={res.data === undefined ? undefined : (c?.name ?? null)}
	outcome={c ? outcomeOf(c) : null}
	facts={c ? { text: `${c.severity} · ${runScopePhaseLabel[c.runScopePhase].toLowerCase()} · ${evaluationModeLabel[c.evaluationMode].toLowerCase()}`, title: `${c.severity} severity · ${runScopePhaseHelp[c.runScopePhase]} · ${evaluationModeHelp[c.evaluationMode]}` } : null}
	description={c?.description ?? null}
	backHref={to('/checks')}
	error={res.error}
	now={app.now}
	history={(c?.history ?? []).map((e) => ({ ...e, run: sqbRun(e.fingerprintRunId) }))}
	evaluationMode={c?.evaluationMode ?? 'violations'}
	historyHelp="Read back from the warehouse, so results of builds from the command line show too."
	{evidence}
	definition={c
		? [
				{ label: 'Kind', value: kindLabel(c) },
				{ label: 'Attached to', value: c.node ? `${c.node}${c.column ? `.${c.column}` : ''}` : attachmentLabel[c.attachment], mono: !!c.node },
				{ label: 'Target type', value: attachmentLabel[c.attachment] },
				{ label: 'Severity', value: c.severity },
				{ label: 'Scope', value: runScopePhaseLabel[c.runScopePhase], title: c.runScopePhase, help: runScopePhaseHelp[c.runScopePhase] },
				{ label: 'Result type', value: evaluationModeLabel[c.evaluationMode], title: c.evaluationMode, help: evaluationModeHelp[c.evaluationMode] },
				{ label: 'Thresholds', value: c.thresholds.length ? c.thresholds.map(thresholdLabel).join(' · ') : '—' }
			]
		: []}
	node={c?.node ? [{ label: c.node, href: app.client.supports('getCatalogNode') ? to(`/catalog/${c.node}?tab=checks`) : null }] : null}
	latest={c?.latest
		? [
				{ label: 'Outcome', value: checkOutcomeLabel[c.latest.outcome], tone: checkOutcomeTone[c.latest.outcome] },
				{ label: 'Result', value: checkValue(c.latest, c.evaluationMode) },
				{ label: 'Last checked', value: `${formatAgo(c.latest.evaluatedAt, app.now)} · ${formatStamp(c.latest.evaluatedAt)}` },
				{ label: 'Run', value: `sqb run ${shortRunId(c.latest.fingerprintRunId)}`, title: c.latest.fingerprintRunId, mono: true }
			]
		: null}
>
	{#snippet missing()}There's no check <code>{id}</code> in the version deployed to {app.location?.name}.{/snippet}
	{#snippet sections()}
		{#if c}
			<Panel title="SQL that ran" note="Last run" audited>
				{#if sql}
					{#if sql.executionError}<div class="msg err">{sql.executionError}</div>{/if}
					{#if sql.evidenceError}<div class="msg err">Evidence couldn't be collected: {sql.evidenceError}</div>{/if}
					{#each [sql.executedSql, sql.measurementSql, sql.evidenceSql].filter((text, i, all) => text && all.indexOf(text) === i) as text, i (i)}
						<CodePreview file="{c.id}.sql" code={text ?? ''} maxLines={30} />
					{:else}
						<p class="faint">No SQL was stored with the latest result.</p>
					{/each}
				{:else if !app.can('view.sql')}
					<p class="faint locked"><LockIcon size={13} /> No access (view.sql)</p>
				{:else if !app.client.supports('getCheckSql')}
					<p class="faint">Not in this demo.</p>
				{:else}
					<GatedButton requires="view.sql" size="sm" busy={sqlBusy} onclick={showSql} hint="Includes execution errors · viewing is audited">Show SQL</GatedButton>
					{#if sqlError}<div class="msg err">{sqlError}</div>{/if}
				{/if}
			</Panel>
		{/if}
	{/snippet}
</CheckView>

<style>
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
	.locked {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12.5px;
	}
</style>
