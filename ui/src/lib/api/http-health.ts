import type { components } from '$control/schema.d.ts';
import type { HealthComponentDetails } from './types/platform';
export { toServerHealth } from '@sqlstack/dagnet-ui/shell/health-reads';
import { toServerHealth } from '@sqlstack/dagnet-ui/shell/health-reads';

type Wire = components['schemas'];

/** Administrators' health details in the UI's shape. */
export function toHealthDetails(wire: Wire['HealthDetails']): HealthComponentDetails[] {
	return wire.components.map((c) => {
		const summary = c.writer_summary;
		return {
			component: c.component, locationId: c.location_id ?? null, host: c.host ?? null,
			errorChain: c.error_chain, requestIds: c.request_ids, writerHold: c.writer_hold ?? null,
			writerBudget: summary?.over_budget_today == null ? undefined : {
				overToday: summary.over_budget_today, longestMs: summary.longest_hour_ms,
				operation: summary.longest_hour_operation, endedAt: summary.longest_hour_ended_at
			}
		};
	});
}
