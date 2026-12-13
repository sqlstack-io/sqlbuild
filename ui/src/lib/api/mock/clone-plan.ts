// A clone job's plan in the mock, as `sqb clone` plans it: each node copied from production into this
// location's target, views recreated, and no origin relation for a node production has never built. With
// `?mock&clone`, any clone job plans the whole project, so `?mock&huge=2600&clone` previews a large clone.

import type { ApiClient } from '../client';
import type { CatalogNode, WorkPlan } from '../types';

const ORIGIN = 'PROD';
const DESTINATION = 'UAT';

/** The schema a node goes into: its relation's, or for the huge project's copies, its layer folder's. */
function schemaOf(n: CatalogNode, byLayer: boolean): string {
	if (byLayer) {
		const layer = n.path.split('/')[3] ?? 'models';
		return layer.toUpperCase();
	}
	return (n.relation?.schema ?? 'ANALYTICS').toUpperCase();
}

/** The plan of cloning these nodes from production; sources are read and assets hold no relation, so neither is cloned. */
export function clonePlanOf(nodes: readonly CatalogNode[], from: string, byLayer = false): WorkPlan {
	const planned = nodes
		.filter((n) => n.kind !== 'source' && n.kind !== 'asset')
		.map((n, i) => {
			const name = n.key.slice(n.key.indexOf(':') + 1).toUpperCase();
			const schema = schemaOf(n, byLayer);
			const fn = n.kind === 'udf' || n.kind === 'table_fn';
			const view = n.kind === 'view' || n.materialization === 'view' || (byLayer && i % 7 === 3);
			// Production never built it: it has nothing to copy from yet.
			const unbuilt = byLayer ? i % 29 === 5 : !n.lastBuild;
			return {
				node: `${fn ? 'function' : n.kind === 'seed' ? 'seed' : 'model'}:${n.key.slice(n.key.indexOf(':') + 1)}`,
				action: fn ? 'recreate_function' : view ? 'recreate_view' : 'copy',
				origin: unbuilt ? null : `${ORIGIN}.${schema}.${name}`,
				destination: `${DESTINATION}.${schema}.${name}`
			};
		});
	return { command: 'clone', from, to: 'uat', nodes: planned };
}

/** The client with every clone job planning the whole project. */
export function cloneProject(client: ApiClient, byLayer: boolean): ApiClient {
	return new Proxy(client, {
		get(target, prop, receiver) {
			if (prop === 'planBuild') {
				return async (...args: Parameters<ApiClient['planBuild']>) => {
					const [scope, , options] = args;
					if (!options?.job) return target.planBuild(...args);
					return { plan: null, work: clonePlanOf(await target.listCatalogNodes(scope), 'prod', byLayer), error: null };
				};
			}
			const value = Reflect.get(target, prop, receiver);
			return typeof value === 'function' ? value.bind(target) : value;
		}
	});
}
