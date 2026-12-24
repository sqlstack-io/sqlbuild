import type { components } from '$control/schema.d.ts';
import type { ServerSettings } from './types/platform';

type Wire = components['schemas'];

/** Null when the server keeps the records until they are removed. */
const days = (n: number | null | undefined) => (n == null ? 'Until removed' : `${n} ${n === 1 ? 'day' : 'days'}`);
const count = (n: number | null | undefined) => (n == null ? 'All' : String(n));

/** The server's own facts, with each kind of record and how long the server keeps it. */
export function toServerSettings(wire: Wire['ServerSettings']): ServerSettings {
	const r = wire.retention;
	return {
		serverVersion: wire.version,
		storage: wire.installation.storage,
		installedAt: wire.installation.installed_at,
		schemaChecksum: wire.installation.schema_checksum,
		schemaAppliedAt: wire.installation.schema_applied_at,
		storeBytes: wire.installation.store_bytes,
		authMode: wire.login_mode,
		schedulerEnabled: wire.scheduler,
		retention: [
			{ name: 'Security audit log', value: days(r.audit_days), description: 'Who did what, and every refusal.' },
			{ name: 'Run logs', value: days(r.run_log_days), description: 'What finished runs logged. The runs themselves are kept.' },
			{ name: 'Logged runs', value: count(r.run_logs_kept), description: 'Newest finished runs per location target that keep their logs.' },
			{ name: 'Published versions', value: count(r.snapshots_kept), description: 'Kept for each location target; older versions are removed.' },
			{ name: 'Builds and check results', value: count(r.state_history_versions), description: 'Newest builds of each node and results of each check copied from the warehouse.' },
			{ name: 'Warehouse row counts', value: days(r.statistics_days), description: 'Row counts and sizes sampled from the warehouse.' },
			{ name: 'Platform problems', value: days(r.platform_alert_days), description: 'Late schedules, failed launches and locations that stopped checking in.' },
			{ name: 'Location check-ins', value: days(r.location_health_days), description: 'Health reports from location processes.' },
			{ name: 'Sensor checks', value: days(r.sensor_evaluation_days), description: 'Each sensor check. Where each sensor is up to is always kept.' },
			{ name: 'Server heartbeats', value: days(r.heartbeat_days), description: 'Check-ins from the servers themselves.' }
		]
	};
}
