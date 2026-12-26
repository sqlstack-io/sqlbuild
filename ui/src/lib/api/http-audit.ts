import { toAuditEntry as toAuditEntryWith } from '@sqlstack/dagnet-ui/audit';
import type { components } from '$control/schema.d.ts';
import type { AuditEntry } from './types/platform';

export { auditMatches } from '@sqlstack/dagnet-ui/audit';

type Wire = components['schemas'];

function fieldsOf(value: unknown): Record<string, unknown> {
	return value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function textOf(value: unknown): string | null {
	return typeof value === 'string' && value !== '' ? value : null;
}

const WORK: Record<string, string> = {
	check_connection: 'Test the warehouse connection',
	sync_warehouse: 'Sync the warehouse copy',
	evaluate_sensor: 'Evaluate a sensor'
};

/** What an allowed action did, from the fields the server records with it; empty when nothing reads better than the raw change. */
function allowedSummary(action: string, after: Record<string, unknown>): string {
	if (action === 'location.work_requested') {
		const work = fieldsOf(after.work);
		const kind = textOf(work.kind) ?? '';
		if (kind === 'plan' && Array.isArray(work.command)) return `Plan sqb ${work.command.join(' ')}`;
		if (kind === 'republish') return `Republish requested by ${textOf(work.requested_by) ?? 'unknown'}: ${textOf(after.reason) ?? ''}`;
		return WORK[kind] ?? kind;
	}
	const run = textOf(after.run_id);
	return run ? `Run ${run.slice(0, 8)}${after.found === false ? ', not found' : ''}` : '';
}

/** A denial is listed under the action it refused, with its decision ID and reason; an allowed action says what it did. */
export const toAuditEntry = (wire: Wire['SecurityAuditEvent']): AuditEntry => toAuditEntryWith(wire, allowedSummary);
