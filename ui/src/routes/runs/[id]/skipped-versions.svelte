<script lang="ts">
	// The header's note when a group run's jobs passed over a newer version. The newest skip shows amber,
	// as how many jobs stayed on which version and why, until a later version is taken up; a click opens what was skipped, when, why, and a link to its changes.
	import * as Popover from '$lib/components/ui/popover';
	import { to } from '$lib/paths';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import type { Run } from '$lib/api';
	import type { RunDetailState } from './state.svelte';

	let { run, view }: { run: Run; view: RunDetailState } = $props();
	const skipped = $derived([...run.skippedVersions].sort((a, b) => b.generation - a.generation));
	/** The newest version any job started on: a skip older than it is history, not a warning. */
	const newestUsed = $derived(view.newestStarted);
	const current = $derived(skipped.find((s) => s.generation > newestUsed) ?? null);
	/** Why a version can't serve a job, as a few words after its number. */
	const why: Record<string, string> = {
		writes_more: 'writes more',
		rewrites_history: 'rewrites history',
		member_removed: 'removes a job',
		group_removed: 'removes the group',
		selection_removed: 'removes nodes',
		unreadable: 'couldn’t be read'
	};
	/** The newest skip as one line: how many jobs stayed, on which version, and why; each skip names one job. */
	const summary = $derived.by(() => {
		if (!current) return null;
		const skips = skipped.filter((s) => s.generation === current.generation);
		const reasons = new Set(skips.map((s) => s.reason));
		const reason = reasons.size === 1 ? (why[current.reason] ?? 'can’t serve them') : 'can’t serve them';
		return `${skips.length === 1 ? '1 job' : `${skips.length} jobs`} stayed on v${newestUsed} · v${current.generation} ${reason}`;
	});
</script>

{#if skipped.length}
	<Popover.Root>
		<!-- raw-button: the header's version note, drawn as amber text beside the version rather than as an action -->
		<Popover.Trigger class="skip-trigger {current ? 'warn' : ''}" data-testid="skipped-versions">
			{summary ?? `${skipped.length === 1 ? '1 version' : `${skipped.length} versions`} skipped`}
		</Popover.Trigger>
		<Popover.Content class="skip-pop" side="bottom" align="start">
			{#each skipped as s (s.generation)}
				{@const pub = view.publication(s.generation)}
				<div class="item" class:past={s !== current}>
					<div class="line1">
						<b>v{s.generation}</b>
						{#if pub}<span class="faint" title={formatStamp(pub.publishedAt)}>published {formatAgo(pub.publishedAt, app.now)}{pub.publishedBy ? ` by ${pub.publishedBy.displayName}` : ''}</span>{/if}
					</div>
					<div>Not used: {s.message}</div>
					{#if s === current}<div class="faint">Jobs stay on v{newestUsed} until a newer version fits.</div>{/if}
					<a href={to(`/changes#gen-${s.generation}`)}>View v{s.generation} changes →</a>
				</div>
			{/each}
		</Popover.Content>
	</Popover.Root>
{/if}

<style>
	:global(.skip-trigger) {
		color: inherit;
		text-decoration: underline dotted;
		text-underline-offset: 3px;
	}
	:global(.skip-trigger.warn) {
		color: var(--sb-warning);
	}
	:global(.skip-pop) {
		width: 300px !important;
		gap: 0 !important;
		padding: 0 !important;
		border-radius: 3px !important;
		font-size: 12.5px !important;
		line-height: 1.5;
	}
	.item {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 10px 12px;
	}
	.item + .item {
		border-top: 1px solid var(--border);
	}
	.item.past {
		color: var(--muted-foreground);
	}
	.line1 {
		display: flex;
		gap: 8px;
		align-items: baseline;
	}
	b {
		font-family: var(--font-mono);
		font-weight: 600;
	}
	.faint {
		color: var(--muted-foreground);
	}
	a {
		margin-top: 4px;
		color: var(--primary);
	}
</style>
