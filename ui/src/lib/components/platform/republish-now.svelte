<script lang="ts">
	import type { RepublishResult, Scope } from '$lib/api';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { errorMessage, publishWords, republishSetLabel, type ActionWords } from '$lib/platform/labels';
	import { app } from '$lib/state/app.svelte';
	import ActionStatus from './action-status.svelte';

	/** "Deploy ● version 7 · 2h ago [Republish]"; publishing runs the discover functions. Below it, the newest republish's discover sets and expectations, whoever asked. */
	type Props = { scope: Scope; snapshot?: { generation: number; publishedAt: string } | null; ondone?: () => void };
	let { scope, snapshot = null, ondone }: Props = $props();

	let publishing = $state<number | null>(null);
	let result = $state<RepublishResult | null>(null);
	let latest = $state<RepublishResult | null>(null);
	let failure = $state<{ at: number; cause: string } | null>(null);
	let done = $state<number | null>(null);
	const words = $derived.by((): ActionWords => {
		if (failure && publishing === null) return { tone: 'failed', label: 'couldn’t republish', title: failure.cause };
		if (result?.state === 'published' && done !== null && publishing === null) {
			const version = result.generation ?? snapshot?.generation;
			return { tone: 'ok', label: `published${version ? ` version ${version}` : ''} · ${formatAgo(new Date(done).toISOString(), Math.max(app.now, done))}`, title: 'Compiled and published again by you; the discover functions ran.' };
		}
		return publishWords(result, publishing, snapshot, app.now);
	});
	const cause = $derived(publishing !== null ? null : (failure?.cause ?? (result?.state === 'failed' ? result.error : null)));
	/** The rows show the click's own result, else the newest republish anyone asked for. */
	const shown = $derived(publishing !== null ? null : (result ?? latest));

	$effect(() => {
		if (!app.client.supports('latestRepublish')) return;
		const asked = scope;
		app.client.latestRepublish(asked).then(
			(read) => {
				if (asked === scope) latest = read;
			},
			() => {}
		);
	});

	async function republish() {
		publishing = Date.now();
		result = null;
		failure = null;
		try {
			result = await app.client.republish(scope);
			done = Date.now();
			ondone?.();
		} catch (error) {
			failure = { at: Date.now(), cause: errorMessage(error) };
		} finally {
			publishing = null;
		}
	}
</script>

<ActionStatus
	lead="Deploy"
	{words}
	{cause}
	testid="republish"
	action={{
		label: 'Republish',
		requires: 'location.republish',
		onclick: republish,
		busy: publishing !== null,
		busyTitle: publishing !== null ? `Publishing since ${formatStamp(new Date(publishing).toISOString())}` : undefined,
		title: 'Compile and publish again, running the discover functions'
	}}
/>
{#if shown && (shown.sets.length || shown.expectations.length)}
	<div class="republish-sets" data-testid="republish-sets">
		{#if result === null && shown.requestedBy}<p class="who">Last republish, requested by {shown.requestedBy}</p>{/if}
		{#if shown.expectations.length}
			<ul class="rows">
				{#each shown.expectations as e (`${e.set}/${e.tag}/${e.expected}`)}
					<li data-testid="republish-expectation" data-met={e.met}>
						<span class="mark" class:bad={!e.met}>{e.met ? 'met' : 'not met'}</span>
						<span class="name">{e.set}</span>
						<span class="tags">expected {e.tag}={e.expected}{e.met ? '' : ` · ${e.error ?? (e.actual !== null ? `serves ${e.actual}` : `no ${e.tag} tag`)}`}</span>
					</li>
				{/each}
			</ul>
		{/if}
		<ul class="rows">
			{#each shown.sets as set (set.name)}
				<li data-testid="republish-set" data-status={set.status}>
					<span class="mark" class:bad={set.status !== 'ok'} title={set.error ?? undefined}>{republishSetLabel(set)}</span>
					<span class="name">{set.name}</span>
					<span class="tags">{Object.entries(set.tags).map(([tag, value]) => `${tag}=${value}`).join(' · ') || 'no tags'}{set.status === 'failed' ? ' (last good)' : ''}</span>
				</li>
			{/each}
		</ul>
	</div>
{/if}

<style>
	/* The newest republish's sets, on a line of their own under the strip. */
	.republish-sets {
		order: 11;
		flex-basis: 100%;
		margin: 2px 0 0 16px;
		font-size: 12px;
	}
	.who {
		margin: 0 0 2px;
		color: var(--muted-foreground);
	}
	.rows {
		display: grid;
		grid-template-columns: max-content max-content 1fr;
		column-gap: 10px;
		row-gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.rows li {
		display: contents;
	}
	.mark {
		color: var(--sb-text-faint);
	}
	.mark.bad {
		color: var(--sb-error);
		font-weight: 500;
	}
	.name {
		font-family: var(--font-mono);
	}
	.tags {
		min-width: 0;
		overflow-wrap: anywhere;
		color: var(--muted-foreground);
		font-family: var(--font-mono);
	}
</style>
