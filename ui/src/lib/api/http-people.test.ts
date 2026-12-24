import { describe, expect, it } from 'vitest';
import { toServerSettings } from './http-people';

describe('toServerSettings', () => {
	it('names each kept record with its own retention', () => {
		const settings = toServerSettings({
			version: '0.205.1',
			login_mode: 'password',
			scheduler: false,
			installation: { storage: 'sqlite', installed_at: '2026-11-01T00:00:00Z', schema_checksum: 'abc', schema_applied_at: '2026-11-01T00:00:00Z', store_bytes: 52428800 },
			retention: { audit_days: 400, run_log_days: 14, run_logs_kept: 200, snapshots_kept: 10, state_history_versions: 5, statistics_days: 90, platform_alert_days: 30, location_health_days: 7, sensor_evaluation_days: 6, heartbeat_days: 1 }
		});
		expect([settings.authMode, settings.schedulerEnabled, settings.storage, settings.storeBytes]).toEqual(['password', false, 'sqlite', 52428800]);
		expect(settings.retention.map((r) => [r.name, r.value])).toEqual([
			['Security audit log', '400 days'],
			['Run logs', '14 days'],
			['Logged runs', '200'],
			['Published versions', '10'],
			['Builds and check results', '5'],
			['Warehouse row counts', '90 days'],
			['Platform problems', '30 days'],
			['Location check-ins', '7 days'],
			['Sensor checks', '6 days'],
			['Server heartbeats', '1 day']
		]);
	});

	it('says a record the server keeps until it is removed has no limit', () => {
		const settings = toServerSettings({
			version: '0.205.1',
			login_mode: 'password',
			scheduler: false,
			installation: { storage: 'sqlite', installed_at: '2026-11-01T00:00:00Z', schema_checksum: 'abc', schema_applied_at: '2026-11-01T00:00:00Z', store_bytes: 52428800 },
			retention: { audit_days: null, run_log_days: 14, run_logs_kept: null, snapshots_kept: 10, state_history_versions: 5, statistics_days: 90, platform_alert_days: 30, location_health_days: 7, sensor_evaluation_days: 6, heartbeat_days: 1 }
		});
		expect(settings.retention.slice(0, 4).map((r) => [r.name, r.value])).toEqual([
			['Security audit log', 'Until removed'],
			['Run logs', '14 days'],
			['Logged runs', 'Until removed'],
			['Published versions', '10']
		]);
	});
});
