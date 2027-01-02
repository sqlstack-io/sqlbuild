<script lang="ts">
	// SQLBuild's plan browser: the shared index and pane, with SQLBuild's sections, its catalog links and
	// its own Renames and migrations pane.
	import { to } from '$lib/paths';
	import { mergePlanPage, type PlanDiff, type PlanDocument, type PlanPage, type PlanPageSection } from '$lib/api';
	import Browser from '@sqlstack/dagnet-ui/plan-browser.svelte';
	import type { PlanBrowserHost } from '@sqlstack/dagnet-ui/plan-browser';
	import { BINARY } from './cant-run';
	import { listed, planGroups, planSectionCounts, planTotals, withoutRows, wontGroups, type PlanGroupKey } from './plan-index';
	import PlanRenames from './plan-renames.svelte';
	import { SECTIONS } from './plan-sections';
	import { migrationSteps } from './plan-steps';
	import type { PlanEntry } from './plan-text';

	const host: PlanBrowserHost<PlanPageSection, PlanGroupKey, PlanDocument, PlanEntry, PlanDiff, PlanPage> = {
		binary: BINARY,
		to,
		index: { planGroups, planSectionCounts, planTotals, wontGroups, listed },
		withoutRows,
		mergePage: mergePlanPage,
		steps: { group: 'renames', count: migrationSteps },
		rowLink: (r) => (r.linked && !/^\d+$/.test(r.name) ? to(`/catalog/model:${r.name}`) : null)
	};

	/**
	 * `section` is the group shown, kept in the address by the page; `more` adds the next page of a
	 * section to `plan`, of `limit` rows; `load` reads a page of rows whose name contains `name`, for the
	 * filter; `diff` reads a model's diff, null when the server has none to give; `refresh` words what
	 * refreshes a held-back job's nodes.
	 */
	let {
		plan,
		section = null,
		onselect,
		more,
		load,
		diff,
		refresh,
		kindOf,
		upstreamOf
	}: {
		plan: PlanDocument;
		section?: string | null;
		onselect: (key: PlanGroupKey | 'cant_run') => void;
		more?: (section: PlanPageSection, limit: number) => Promise<void>;
		load?: (section: PlanPageSection, offset: number, limit: number, name: string) => Promise<PlanPage>;
		diff?: (model: string) => Promise<PlanDiff | null>;
		refresh?: (job: string) => string;
		/** A node's kind and its upstream keys, from the catalog, for the Can't run pane. */
		kindOf?: (key: string) => string;
		upstreamOf?: (key: string) => string[];
	} = $props();

	const known = new Set<string>(SECTIONS.map((s) => s.section));
	/** Sections a newer server counts that this page can't list, so their rows are never silently left out. */
	const unknown = $derived((plan.sections ?? []).filter((s) => !known.has(s.section)));
	const empty = $derived(!planGroups(plan).length && !plan.cant_run?.length);
</script>

<!-- The Renames and migrations pane lists renamed models and migration steps apart, and loads its own sections. -->
{#snippet renames(counts: Parameters<typeof planTotals>[0])}
	<PlanRenames {plan} {counts} {more} {load} />
{/snippet}

{#if unknown.length}
	<p class="plan-note" data-testid="plan-unknown-sections">This page can't list {unknown.map((s) => `${s.total.toLocaleString()} ${s.section.replaceAll('_', ' ')}`).join(', ')} of this plan; <code>sqb plan</code> lists them.</p>
{/if}
{#if empty}
	<p class="plan-note" data-testid="plan-empty">This plan runs nothing: it has no models, seeds, loads or Python nodes to run, and no warnings.</p>
{:else}
	<Browser {host} panes={{ renames }} {plan} {section} {onselect} {more} {load} {diff} {refresh} {kindOf} {upstreamOf} />
{/if}

<style>
	.plan-note {
		margin: 16px;
		font-size: 13px;
		color: var(--muted-foreground);
	}
</style>
