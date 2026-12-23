<script lang="ts" generics="P">
	// A job group's plan: its jobs as cards, stage under stage, then the plan of the job picked or why it couldn't be
	// planned. The host draws a job's plan and counts what it will run.
	import type { Snippet } from 'svelte';
	import { noun, plural } from '@sqlstack/ui-kit/counts';
	import { memberRelations, memberTimeNote, memberTitle, planStages, stageTotals, type GroupPlanMember } from './group-plan';
	import type { JobGroupMember } from './group-waits';

	let { members, waits, member = $bindable(), hovered = $bindable(), willRun, errorText, plan }: {
		/** The group's member jobs, in its order. */
		members: GroupPlanMember<P>[];
		/** The members as the group's waits read them; null until they are known. */
		waits: JobGroupMember[] | null;
		/** The member whose plan shows; none until one is picked. */
		member: string | null;
		/** The member card under the pointer or focused, whose waits light up over the picked member's. */
		hovered: string | null;
		/** The nodes a member's plan will run; null for a member that couldn't be planned. */
		willRun: (member: GroupPlanMember<P>) => number | null;
		/** A member's planning error as shown. */
		errorText: (error: string) => string | null | undefined;
		/** A member job's plan. */
		plan: Snippet<[P]>;
	} = $props();

	const groupStages = $derived(planStages(members));
	const totals = $derived(stageTotals(members, willRun));
	const memberShown = $derived(members.find((m) => m.job === member) ?? null);
	/** The members the hovered or picked member waits for, and those waiting for it. */
	const relations = $derived.by(() => {
		const focus = hovered ?? member;
		return focus && waits ? memberRelations(focus, waits) : null;
	});
</script>

<div class="group-plan" data-testid="group-plan">
	<p class="group-totals" data-testid="group-plan-totals"><b>{totals.jobs.toLocaleString()}</b> {noun(totals.jobs, 'job')} in <b>{groupStages.length}</b> {noun(groupStages.length, 'stage')} <span>·</span> <b>{totals.toRun.toLocaleString()}</b> to run</p>
	<div class="stages" role="group" aria-label="Jobs in the group, by stage">
		{#each groupStages as stage (stage.stage)}
			{@const counts = stageTotals(stage.members, willRun)}
			<section class="stage-row" data-testid="plan-stage" data-stage={stage.stage}>
				<h3 class="stage-label">Stage {stage.stage + 1} <span>·</span> {plural(counts.jobs, 'job')} <span>·</span> {counts.toRun.toLocaleString()} to run</h3>
				<div class="cards">
					{#each stage.members as m (m.job)}
						{@const runs = willRun(m)}
						{@const relation = relations?.get(m.job)}
						<!-- raw-button: picks the member whose plan shows below; picking it again shows the group's totals -->
						<button
							class="member"
							class:on={m.job === member}
							class:failed={!!m.error}
							class:up={relation?.side === 'up'}
							class:down={relation?.side === 'down'}
							aria-pressed={m.job === member}
							data-testid="plan-member"
							data-job={m.job}
							data-relation={relation?.side}
							title={memberTitle(m.job, waits)}
							onclick={() => (member = member === m.job ? null : m.job)}
							onpointerenter={() => (hovered = m.job)}
							onpointerleave={() => (hovered = null)}
							onfocus={() => (hovered = m.job)}
							onblur={() => (hovered = null)}
						>
							<span class="name mono">{m.job}</span>
							<span class="count">{m.error ? "Couldn't plan" : `${(runs ?? 0).toLocaleString()} to run`}</span>
							{#if memberTimeNote(m.job, waits)}<span class="time-note" data-testid="plan-member-time">{memberTimeNote(m.job, waits)}</span>{/if}
						</button>
					{/each}
				</div>
			</section>
		{/each}
	</div>
	{#if !members.length}
		<p class="faint graph-note">No job in the group selects a node.</p>
	{:else if !memberShown}
		<p class="faint graph-note" data-testid="group-plan-pick">Pick a job to see its plan.</p>
	{:else if memberShown?.error}
		<div class="member-error" data-testid="plan-member-error">
			<b>{memberShown.job} couldn't be planned</b>
			<pre>{errorText(memberShown.error)}</pre>
		</div>
	{:else if memberShown?.plan}
		{#key memberShown.job}
			{@render plan(memberShown.plan)}
		{/key}
	{/if}
</div>

<style>
	/* A group's plan: its stages one under another, each a header and its jobs' cards, then the plan of the job picked, as wide as a plan. */
	.group-plan {
		display: flex;
		max-width: calc(230px + 24px + 1100px);
		flex-direction: column;
		gap: 14px;
	}
	.group-totals {
		margin: 0;
		font-size: 13px;
	}
	.group-totals span,
	.stage-label span {
		color: var(--sb-text-faint);
	}
	.stages {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding-bottom: 14px;
		border-bottom: 1px solid var(--border);
	}
	.stage-label {
		margin: 0 0 6px;
		padding: 0 2px;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr));
		gap: 6px;
	}
	.member {
		display: flex;
		min-width: 0;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
		padding: 5px 9px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--card);
		color: var(--foreground);
		font-size: 12.5px;
		text-align: left;
		cursor: pointer;
	}
	.member .name {
		overflow: hidden;
		min-width: 0;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.member:hover {
		background: var(--sb-hover);
	}
	.member.on {
		border-color: var(--primary);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	/* The jobs the hovered or picked job waits for, and those waiting for it. */
	.member.up,
	.member.down {
		border-color: color-mix(in srgb, var(--primary) 55%, var(--border));
		background: color-mix(in srgb, var(--primary) 6%, var(--card));
	}
	.member .count {
		flex: none;
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.member:has(.time-note) {
		flex-wrap: wrap;
		row-gap: 2px;
	}
	.member:has(.time-note) .name {
		flex: 1 1 0;
	}
	.member .time-note {
		flex: 1 0 100%;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.member.failed {
		border-color: color-mix(in srgb, var(--sb-error) 45%, var(--border));
	}
	.member.failed .count {
		color: var(--sb-error);
	}
	.member-error {
		padding: 10px 12px;
		border: 1px solid color-mix(in srgb, var(--sb-error) 35%, var(--border));
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--sb-error) 7%, transparent);
		color: var(--sb-error);
		font-size: 12.5px;
	}
	.member-error pre {
		margin: 6px 0 0;
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	.graph-note {
		margin: 0 0 8px;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--sb-text-faint);
		font-size: 12px;
	}
</style>
