import { toServerSettings as serverSettings } from '@sqlstack/dagnet-ui/settings';
import type { components } from '$control/schema.d.ts';
import type { ServerSettings } from './types/platform';

type Wire = components['schemas'];

/** The server's own facts, with each kind of record and how long the server keeps it. */
export function toServerSettings(wire: Wire['ServerSettings']): ServerSettings {
	const kinds = ['audit_days', 'run_log_days', 'run_logs_kept', 'snapshots_kept', 'state_history_versions', 'statistics_days', 'platform_alert_days', 'location_health_days', 'sensor_evaluation_days', 'heartbeat_days'] as const;
	const retention = Object.fromEntries(kinds.map((key) => [key, wire.retention[key] ?? null]));
	return serverSettings({ ...wire, retention }, kinds, {
		run_log_days: 'What finished runs logged. The runs themselves are kept.',
		state_history_versions: 'Newest builds of each node and results of each check copied from the warehouse.'
	});
}
