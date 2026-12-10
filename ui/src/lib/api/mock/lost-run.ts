// `?lost`: run e3f8's worker was lost before it stopped its warehouse statements, so it still blocks the
// nodes it was building and daily_revenue, which run a7c1 then failed for it, until 20 minutes from load.
// Confirm stopped clears the block on both pages and in Maintenance's Claims tab.
import type { ApiClient } from '../client';
import { ApiError } from '../client';
import type { LostRunBlock, LostRunBlocks } from '../types';

const LOST = 'run-e3f8';
const BLOCKED = 'run-a7c1';
const BLOCKED_NODE = 'daily_revenue';

/** `client`, where run e3f8 blocks its unfinished nodes and run a7c1 failed daily_revenue for it. */
export function lostRun(client: ApiClient): ApiClient {
	const lostAt = new Date(Date.now() - 10 * 60_000).toISOString();
	const clearsAt = new Date(Date.now() + 20 * 60_000).toISOString();
	let confirmed = false;
	async function block(scope: Parameters<ApiClient['readLostRunBlocks']>[0]): Promise<LostRunBlock | null> {
		if (confirmed) return null;
		const lost = await client.getRunDetail(scope, LOST);
		const unfinished = (lost?.nodes ?? []).filter((n) => n.errorCode === 'R013').map((n) => n.nodeKey);
		return { runId: LOST, nodeKeys: [...unfinished, BLOCKED_NODE], lostAt, clearsAt, warehouseUser: 'etl_runner' };
	}
	const overrides: Partial<ApiClient> = {
		async getRunDetail(scope, runId) {
			const detail = await client.getRunDetail(scope, runId);
			if (!detail || runId !== BLOCKED) return detail;
			const message = `${BLOCKED_NODE} wasn't written: run ${LOST} ended without its worker stopping its statements, which may still write it, and the warehouse couldn't list them`;
			const nodes = detail.nodes.map((n) => (n.nodeKey === BLOCKED_NODE ? { ...n, errorCode: 'R015', errorMessage: message, errorDetail: message } : n));
			return { ...detail, nodes };
		},
		async readLostRunBlocks(scope, runId): Promise<LostRunBlocks> {
			const held = await block(scope);
			if (runId === LOST) return { blockedBy: [], blocking: held };
			if (runId === BLOCKED && held) return { blockedBy: [{ ...held, nodeKeys: [BLOCKED_NODE] }], blocking: null };
			return { blockedBy: [], blocking: null };
		},
		async listLostRunBlocks(scope): Promise<LostRunBlock[]> {
			const held = await block(scope);
			return held ? [held] : [];
		},
		async confirmStopped(scope, runId, reason): Promise<string[]> {
			const held = runId === LOST ? await block(scope) : null;
			if (!held) throw new ApiError(`run ${runId} no longer blocks any node`, 400);
			if (!reason.trim()) throw new ApiError('confirming a run’s statements stopped needs a reason', 400);
			confirmed = true;
			return held.nodeKeys;
		}
	};
	return new Proxy(client, {
		get(target, prop, receiver) {
			const override = overrides[prop as keyof ApiClient];
			if (override) return override;
			const value = Reflect.get(target, prop, receiver);
			return typeof value === 'function' ? value.bind(target) : value;
		}
	});
}
