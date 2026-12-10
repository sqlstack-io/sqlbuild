// A project the size of a real one, for looking at Lineage's overview and for the layout test: 13
// top-level folders seven layers deep, too wide to show whole at a readable zoom, each with staging and marts
// subfolders, about 400 nodes, more than Lineage draws one by one, so it opens by folder. Turned on
// with `?mock&large`. Pure apart from wrapping the client it is given.

import type { ApiClient } from '../client';
import type { PlanDocument, PlanPage, PlanResult } from '../types';
import { largePlanDocument, planModelDiff, planPage, planSummary } from './large-plan';
import { recordPlanDiff, recordPlanRows } from './plan-rows-log';
import { summaryPlanDocument } from './plan-summary-mockup';
import type { CatalogNode } from '../types';
import { newRequestId } from '$lib/browser/request-id';

const LAYERS = [['sources'], ['seeds', 'orders'], ['customers', 'inventory'], ['payments', 'shipping'], ['returns', 'pricing'], ['suppliers', 'regions'], ['finance', 'marketing']];
const PER_SUBFOLDER = 15;

/** The models' last name parts, one per model of a subfolder. */
const NOUNS = ['events', 'daily_totals', 'snapshot', 'latest', 'history', 'summary', 'mapped', 'enriched', 'curated', 'keys', 'lookup', 'changes', 'facts', 'rollup', 'audit_trail'];

/** The large project's nodes, each a copy of `template` with its own key, folder and lineage. */
export function largeProjectNodes(template: CatalogNode): CatalogNode[] {
	const nodes: CatalogNode[] = [];
	const marts = new Map<string, string[]>();
	LAYERS.forEach((layer, depth) => {
		layer.forEach((folder, f) => {
			// Each folder reads the marts of two folders in the layer before it.
			const before = LAYERS[depth - 1] ?? [];
			const feeds = before.length ? [before[f % before.length], before[(f + 1) % before.length]].flatMap((b) => marts.get(b) ?? []) : [];
			// Names as projects write them, layered with `__`: the same endings recur across layers and
			// folders, so a zoomed-out card needs more of its name to tell it apart.
			const staging = Array.from({ length: PER_SUBFOLDER }, (_, i) => `${folder}__stg__${NOUNS[i % NOUNS.length]}`);
			const mart = Array.from({ length: PER_SUBFOLDER }, (_, i) => `${folder}__mart__${NOUNS[i % NOUNS.length]}`);
			staging.forEach((key, i) =>
				nodes.push({ ...template, key, group: `${folder}/staging`, path: `sql/models/${folder}/staging/${key}.sql`, upstream: feeds.length ? [feeds[i % feeds.length]] : [], description: `Staged ${folder} data` })
			);
			mart.forEach((key, i) => nodes.push({ ...template, key, group: `${folder}/marts`, path: `sql/models/${folder}/marts/${key}.sql`, upstream: [staging[i], staging[(i + 1) % staging.length]], description: `${folder} mart` }));
			marts.set(folder, mart);
			// Finance also reconciles against the orders marts directly, a read across five layers.
			if (folder === 'finance') nodes.find((n) => n.key === staging[0])!.upstream.push(marts.get('orders')![0]);
		});
	});
	// Folders that read each other, as real projects' do: Python models read the sources marts, a seeds
	// model reads a Python one, and a sources model reads a seeds mart, so python, sources and seeds form
	// one loop of folders while every node still reads only nodes before it.
	const [sources, seeds] = [marts.get('sources')!, marts.get('seeds')!];
	const python = ['scores', 'forecast', 'clusters', 'scores_daily', 'forecast_weekly', 'clusters_labelled'].map((noun) => `python__${noun}`);
	python.forEach((key, i) => nodes.push({ ...template, key, group: 'python', path: `sql/models/python/${key}.py`, upstream: [i < 3 ? sources[i] : python[i - 3]], description: 'Python model' }));
	const node = (key: string) => nodes.find((n) => n.key === key)!;
	node(`seeds__stg__${NOUNS[10]}`).upstream.push(python[5]);
	node(`sources__stg__${NOUNS[13]}`).upstream.push(seeds[0]);
	node(`customers__stg__${NOUNS[0]}`).upstream.push(python[4]);
	// Most of the project is current; a few folders wait on a rebuild, and two models failed their last build.
	const waiting = new Set(['python', 'payments', 'finance']);
	for (const n of nodes) if (!waiting.has(n.key.split('__')[0])) Object.assign(n, { status: 'current', stale: [] });
	for (const key of [`returns__mart__${NOUNS[2]}`, `python__forecast`]) Object.assign(node(key), { status: 'failed' });
	return nodes;
}

/** The large plans planned so far, by request, for their pages. */
const plans = new Map<string, PlanDocument>();

/**
 * The client with its catalog replaced by the large project, and a build planned as the large plan;
 * `summary` plans the plan summary's mock plan instead (CHI-1563).
 */
export function largeProject(client: ApiClient, { summary = false }: { summary?: boolean } = {}): ApiClient {
	return new Proxy(client, {
		get(target, prop, receiver) {
			const value = Reflect.get(target, prop, receiver);
			if (prop === 'planBuild') {
				return async (...args: Parameters<ApiClient['planBuild']>): Promise<PlanResult> => {
					const result = await target.planBuild(...args);
					if (!result.plan) return result;
					const changed = args[1].some((t) => t === '--changed' || t.startsWith('--changed='));
					const doc = summary ? summaryPlanDocument(changed) : largePlanDocument(changed);
					const requestId = newRequestId();
					plans.set(requestId, doc);
					return { plan: { ...planSummary(doc), timings: result.plan.timings }, error: null, requestId };
				};
			}
			if (prop === 'planRows') {
				return async (...[scope, requestId, section, offset, limit, name]: Parameters<ApiClient['planRows']>): Promise<PlanPage> => {
					const doc = plans.get(requestId);
					if (!doc) return target.planRows(scope, requestId, section, offset, limit, name);
					recordPlanRows(section, offset, limit, name);
					await new Promise((resolve) => setTimeout(resolve, 120));
					// The browser suite sets `window.__sqbFailPlanRows` to make every read fail, as an expired plan's do.
					if ((globalThis as { __sqbFailPlanRows?: boolean }).__sqbFailPlanRows) throw new Error('The plan has expired; plan again.');
					return planPage(doc, section, offset, limit, name);
				};
			}
			if (prop === 'planDiff') {
				return async (...[scope, requestId, model]: Parameters<ApiClient['planDiff']>) => {
					const doc = plans.get(requestId);
					if (!doc) return target.planDiff(scope, requestId, model);
					recordPlanDiff(model);
					await new Promise((resolve) => setTimeout(resolve, 80));
					return planModelDiff(doc, model);
				};
			}
			// Folder links select `path:<folder>`, and a bare name selects its node: the large project answers
			// both from its own nodes, so a selection can hold whole folders and nodes outside them.
			if (prop === 'evaluateSelection') {
				return async (...[scope, request]: Parameters<ApiClient['evaluateSelection']>) => {
					const real = await target.listCatalogNodes(scope);
					const template = real.find((n) => n.kind === 'table') ?? real[0];
					const large = largeProjectNodes(template);
					const terms = request.select.split(/\s+/).filter(Boolean);
					const paths = terms.filter((t) => t.startsWith('path:')).map((t) => t.slice(5).replace(/\/$/, ''));
					const names = new Set(terms.filter((t) => !t.startsWith('path:')));
					if (!terms.length || request.exclude.trim() || [...names].some((name) => !large.some((n) => n.key === name))) return target.evaluateSelection(scope, request);
					const keys = large.filter((n) => names.has(n.key) || paths.some((p) => n.path.startsWith(`${p}/`))).map((n) => n.key).sort();
					return { snapshotId: null, count: keys.length, audits: 0, keys, nextOffset: null, error: null };
				};
			}
			if (prop !== 'listCatalogNodes') return typeof value === 'function' ? value.bind(target) : value;
			return async (...args: Parameters<ApiClient['listCatalogNodes']>) => {
				const real = await target.listCatalogNodes(...args);
				const template = real.find((n) => n.kind === 'table') ?? real[0];
				return template ? largeProjectNodes(template) : real;
			};
		}
	});
}
