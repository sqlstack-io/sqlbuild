<script lang="ts">
	// MOCK-UP (mock/group-run-ui): a group run's members against the states their nodes are in, as Dagster
	// shows a backfill's partitions. Each count is a link that scopes the page to the member.
	import RunStatusPill from '$lib/components/operate/run-status-pill.svelte';
	import { app } from '$lib/state/app.svelte';
	import { formatStamp } from '$lib/format/time';
	import { spanText, type MemberCounts, type MemberSummary } from './utils/group-members';

	let { members, onpick }: { members: MemberSummary[]; onpick: (runId: string, failedOnly?: boolean) => void } = $props();

	const STATES: { key: keyof MemberCounts; label: string; tone: string }[] = [
		{ key: 'built', label: 'Built', tone: 'var(--sb-success)' },
		{ key: 'failed', label: 'Failed', tone: 'var(--sb-error)' },
		{ key: 'skipped', label: 'Skipped', tone: 'var(--sb-warning)' },
		{ key: 'running', label: 'Running', tone: 'var(--sb-running)' },
		{ key: 'waiting', label: 'Waiting', tone: 'var(--sb-text-faint)' }
	];
	const totals = $derived(STATES.map((s) => members.reduce((a, m) => a + m.counts[s.key], 0)));
</script>

<div class="overview sb-scroll">
	<table>
		<thead>
			<tr>
				<th class="job">Job</th>
				<th class="status">Status</th>
				<th class="mix">Nodes</th>
				{#each STATES as s (s.key)}<th class="num">{s.label}</th>{/each}
				<th class="num">Started</th>
				<th class="num">Duration</th>
			</tr>
		</thead>
		<tbody>
			{#each members as m (m.run.id)}
				<tr>
					<td class="job"><button class="link mono" onclick={() => onpick(m.run.id)} title="Show only {m.key} on this page">{m.key}</button>{#if m.waitingFor.length}<span class="faint waits"> waits for {m.waitingFor.join(', ')}</span>{/if}</td>
					<td class="status"><RunStatusPill status={m.run.status} /></td>
					<td class="mix" title="{m.counts.total.toLocaleString('en')} nodes">
						<span class="bar">
							{#each STATES as s (s.key)}{#if m.counts[s.key]}<i style:flex={m.counts[s.key]} style:background={s.tone}></i>{/if}{/each}
						</span>
					</td>
					{#each STATES as s (s.key)}
						<td class="num" class:zero={!m.counts[s.key]} class:bad={s.key === 'failed' && m.counts.failed > 0}>
							{#if s.key === 'failed' && m.counts.failed}<button class="link bad" onclick={() => onpick(m.run.id, true)}>{m.counts.failed} ›</button>{:else}{m.counts[s.key] ? m.counts[s.key].toLocaleString('en') : '–'}{/if}
						</td>
					{/each}
					<td class="num faint" title={m.run.startedAt ? formatStamp(m.run.startedAt) : undefined}>{m.run.startedAt ? new Date(m.run.startedAt).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' }) : '–'}</td>
					<td class="num">{m.start != null ? spanText((m.end ?? app.now) - m.start) : '–'}</td>
				</tr>
			{/each}
		</tbody>
		<tfoot>
			<tr>
				<td class="job">{members.length} jobs</td>
				<td></td>
				<td></td>
				{#each totals as t, i (i)}<td class="num" class:bad={STATES[i].key === 'failed' && t > 0}>{t.toLocaleString('en')}</td>{/each}
				<td></td>
				<td></td>
			</tr>
		</tfoot>
	</table>
</div>

<style>
	.overview {
		min-height: 0;
		flex: 1;
		overflow: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 12.5px;
		font-variant-numeric: tabular-nums;
	}
	th {
		position: sticky;
		top: 0;
		z-index: 1;
		padding: 7px 12px;
		border-bottom: 1px solid var(--border);
		background: var(--card);
		color: var(--sb-text-faint);
		font-size: 11.5px;
		font-weight: 500;
		text-align: left;
		white-space: nowrap;
	}
	td {
		padding: 5px 12px;
		border-bottom: 1px solid var(--border-subtle);
		white-space: nowrap;
	}
	tfoot td {
		border-bottom: none;
		color: var(--sb-text-faint);
		font-weight: 500;
	}
	.num {
		width: 1%;
		text-align: right;
	}
	.zero {
		color: var(--sb-text-faint);
	}
	.bad {
		color: var(--sb-error);
	}
	.status {
		width: 1%;
	}
	.mix {
		width: 22%;
		min-width: 140px;
	}
	.bar {
		display: flex;
		overflow: hidden;
		height: 8px;
		gap: 1px;
		border-radius: 2px;
		background: var(--muted);
	}
	.bar i {
		min-width: 2px;
	}
	.mono {
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
	}
	.link {
		color: var(--foreground);
	}
	.link:hover {
		color: var(--primary);
		text-decoration: underline;
	}
	.link.bad {
		color: var(--sb-error);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.waits {
		font-size: 11.5px;
	}
</style>
