<script lang="ts">
	// The header's note when a group run's jobs passed over a newer version. The newest skip shows amber,
	// as how many jobs kept which version and why, until a later version is taken up; a click opens what was skipped, when, why, and a link to its changes.
	import * as Popover from '$lib/components/ui/popover';
	import { to } from '$lib/paths';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import type { Run } from '$lib/api';
	import type { RunDetailState } from './state.svelte';
	import { latestAttempts } from './utils/members';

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
		group_removed: 'removes the job group',
		selection_removed: 'removes nodes',
		database_file_changed: 'changes the database file',
		unreadable: 'couldn’t be read'
	};
	/** The version the skipping jobs stayed on: their latest attempts' own, or the newest in use before any of them starts. */
	function kept(jobs: string[]): string {
		const attempts = latestAttempts(view.detail?.children ?? []).filter((c) => c.jobKey && jobs.includes(c.jobKey) && c.startedAt);
		const versions = new Set(attempts.flatMap((c) => (c.snapshotGeneration === null ? [] : [c.snapshotGeneration])));
		if (versions.size > 1) return 'kept older versions';
		return `kept v${versions.size ? [...versions][0] : newestUsed}`;
	}
	/** The newest skip as one line: how many jobs passed over it, the version they kept, and why the newer one can't serve them. */
	const summary = $derived.by(() => {
		if (!current) return null;
		const skips = skipped.filter((s) => s.generation === current.generation);
		const jobs = new Set(skips.map((s) => s.job)).size;
		const reasons = new Set(skips.map((s) => s.reason));
		const reason = reasons.size === 1 ? (why[current.reason] ?? 'can’t serve them') : 'can’t serve them';
		return `${jobs === 1 ? '1 job' : `${jobs} jobs`} ${kept(skips.map((s) => s.job))} · v${current.generation} ${reason}`;
	});
	/** Each skipped version once, newest first, with its distinct reasons; a few show, the rest as a count. */
	const SHOWN = 3;
	const versions = $derived.by(() => {
		const by = new Map<number, string[]>();
		for (const s of skipped) {
			const messages = by.get(s.generation) ?? [];
			if (!messages.includes(s.message)) messages.push(s.message);
			by.set(s.generation, messages);
		}
		return [...by].map(([generation, messages]) => ({ generation, messages }));
	});
</script>

{#if skipped.length}
	<Popover.Root>
		<!-- raw-button: the header's version note, drawn as amber text beside the version rather than as an action -->
		<Popover.Trigger class="skip-trigger {current ? 'warn' : ''}" data-testid="skipped-versions">
			{summary ?? `${skipped.length === 1 ? '1 version' : `${skipped.length} versions`} skipped`}
		</Popover.Trigger>
		<Popover.Content class="skip-pop" side="bottom" align="start">
			{#each versions as v (v.generation)}
				{@const pub = view.publication(v.generation)}
				<div class="item" class:past={v.generation !== current?.generation}>
					<div class="line1">
						<b>v{v.generation}</b>
						{#if pub}<span class="faint" title={formatStamp(pub.publishedAt)}>published {formatAgo(pub.publishedAt, app.now)}{pub.publishedBy ? ` by ${pub.publishedBy.displayName}` : ''}</span>{/if}
					</div>
					{#each v.messages.slice(0, SHOWN) as message (message)}<div>Not used: {message}</div>{/each}
					{#if v.messages.length > SHOWN}<div class="faint">and {v.messages.length - SHOWN} more</div>{/if}
					<a href={to(`/changes#gen-${v.generation}`)}>View v{v.generation} changes →</a>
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
		border-radius: var(--radius) !important;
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
