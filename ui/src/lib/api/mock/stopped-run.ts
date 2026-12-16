// `?stopped`: run f1a9's command failed before any of its nodes started, as a server reports it with the command's
// own error and `sqb`'s advice. `?stopped=code`: a server that sends only the error's code. `?stopped=old`: an older
// server, whose reason only names the first node that never ran.
import type { ApiClient } from '../client';
import type { RunFailure } from '../types';

const STOPPED = 'run-f1a9';
const MESSAGE = 'the cursor window would not apply to loaders without cursor_column: raw_orders';
const HELP = 'declare cursor_column on the raw_orders loader, or exclude it from the selection';

/** `client`, where run f1a9 failed as `variant` says, every node it selected left unrun. */
export function stoppedRun(client: ApiClient, variant: string | null): ApiClient {
	const overrides: Partial<ApiClient> = {
		async getRunDetail(scope, runId) {
			const detail = await client.getRunDetail(scope, runId);
			if (!detail || runId !== STOPPED) return detail;
			const nodes = detail.nodes.map((n) => ({ ...n, status: 'not_run' as const }));
			const verdict = `${nodes[0]?.nodeKey ?? 'raw_orders'} and ${Math.max(0, nodes.length - 1)} more never ran`;
			const failure: RunFailure =
				variant === 'code'
					? { phase: 'build', code: 'X000', message: null, help: null }
					: variant === 'old'
						? { phase: 'build', code: 'X000', message: verdict }
						: { phase: 'build', code: 'X000', message: MESSAGE, help: HELP };
			const nodeCounts = { success: 0, warn: 0, failed: 0, skipped: 0, notRun: nodes.length, running: 0, pending: 0 };
			return { ...detail, nodes, run: { ...detail.run, status: 'failed', statusReason: verdict, failure, nodeCounts } };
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
