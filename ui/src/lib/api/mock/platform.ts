// Mock data and behaviour for the Platform and Admin areas. Neutral example
// data only: a fictional waffle shop and its analytics team.

import { ApiError } from '../client';
import { CAPABILITIES } from '../types';
import type { PlatformApi } from '../platform-client';
import type { LocalChangeBus } from '../signals';
import type {
	HealthComponent,
	HealthComponentDetails,
	ServerHealth,
	AccessDecision,
	AccessExplanation,
	AccessOverview,
	AccessQuery,
	Account,
	AuditEntry,
	AuditQuery,
	AuthMode,
	BuiltInRole,
	Capability,
	ConnectionDetails,
	ConnectionTest,
	EffectiveAccess,
	IssuedToken,
	KeyRotation,
	NewServiceAccount,
	ServiceAccount,
	ServiceAccountKey,
	JanitorEvent,
	Location,
	LocationDetail,
	LocationSummary,
	LocationToken,
	MaintenanceHistory,
	MigrationEvent,
	NewPasswordAccount,
	OldNameView,
	PlatformEvent,
	PlatformEventLink,
	PlatformEventReaction,
	PlatformEventQuery,
	PlatformEventRecord,
	PlatformHealth,
	Principal,
	ProviderConnection,
	RelationName,
	RoleAssignment,
	RoleAssignmentRequest,
	RoleDefinition,
	RoleDetail,
	RoleGrant,
	Scope,
	ServerSettings,
	SettingField,
	ProviderSetting,
	SsoMapping,
	WarehouseConnection
} from '../types';

/** A warehouse connection as the fixtures declare it; the client sees only what its checks and syncs report. */
type MockWarehouse = {
	name: string;
	target: string;
	adapter: string;
	purpose: 'target' | 'catalog';
	sourceFile: string;
	settings: SettingField[];
	values: Record<string, string | number | boolean>;
	lastTest: ConnectionTest | null;
};

/** The non-secret settings a mock connection would publish: values as set, defaults otherwise, and the sign-in method by name. */
function mockConnectionDetails(c: MockWarehouse): ConnectionDetails {
	const value = (key: string): string | null => {
		const v = c.values[key] ?? c.settings.find((f) => f.key === key)?.default;
		return v === undefined ? null : String(v);
	};
	const secret = c.settings.find((f) => f.type === 'secret')?.key;
	return {
		adapter: c.adapter,
		account: value('account'),
		host: value('host') ?? value('path'),
		user: value('user'),
		role: value('role'),
		warehouse: value('warehouse'),
		database: value('database') ?? value('dbname'),
		authMethod: secret === 'private_key' ? 'key_pair' : secret === 'password' ? 'password' : 'none',
		// Snowflake connects with session warehouses; these fixtures' connections read theirs from the environment.
		warehouses: c.adapter === 'snowflake' ? [{ group: 'build', job: null, warehouse: value('warehouse'), name: null, origin: 'connection', setting: `${c.sourceFile} warehouse`, environment: ['SNOWFLAKE_WAREHOUSE'] }] : []
	};
}
import {
	ADMIN_ONLY,
	baseGrantsOf,
	definitionText,
	effective,
	explain,
	missingForGrant,
	plainAction,
	recentlyMatchedCount,
	roleAvailableAt,
	selectorMatches,
	type AccessData
} from './access';
import { LOCATION_MARKETING, LOCATION_SHOP, LOCATION_SHOP_DEV, LOCATION_SHOP_STAGING, ROLE_CAPABILITIES, SHOP_LOCATIONS } from './fixtures';
import { poolCapWarnings, triggerId } from './operate';
import { newServiceKey, serviceAccountAudit, serviceAccountFixtures } from './service-accounts';
import { ALEX, CI_ACCOUNT, DEMO_USER, JORDAN, OPS_USER, REPORTING, RILEY, SAM, SYSTEM, MORGAN } from './principals';

const MIN = 60_000;
const DAY = 24 * 60 * MIN;

export type MockPlatformContext = {
	now: number;
	role: BuiltInRole;
	events: 'default' | 'none' | 'all';
	serverVersion: string;
	/** How people sign in; only password sign-in can add people. */
	authMode: AuthMode;
	user: Principal;
	/** `none` starts with no service accounts (`?serviceaccounts=none`). */
	serviceAccounts: 'default' | 'none';
	locations: Location[];
	changes: LocalChangeBus;
	platformEvents: () => PlatformEvent[];
	reply: <T>(value: T) => Promise<T>;
};

function relation(schema: string, name: string): RelationName {
	return { database: 'WAFFLE_SHOP', schema, name };
}

function randomHex(length: number): string {
	const bytes = new Uint8Array(Math.ceil(length / 2));
	crypto.getRandomValues(bytes);
	return [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('').slice(0, length);
}

function createPlatformFixtures(now: number, role: BuiltInRole) {
	const ago = (minutes: number) => new Date(now - minutes * MIN).toISOString();
	const ahead = (minutes: number) => new Date(now + minutes * MIN).toISOString();
	const days = (n: number) => n * 24 * 60;

	// ---- accounts ----
	const accounts: Account[] = [
		{ ...DEMO_USER, kind: 'user', email: 'demo@example.com', source: 'oidc', ssoGroups: [], createdAt: ago(days(210)), lastSeenAt: ago(0.1), disabled: false, activeSessions: 2 },
		{ ...ALEX, kind: 'user', email: 'alex@example.com', source: 'oidc', ssoGroups: ['analytics-eng'], createdAt: ago(days(180)), lastSeenAt: ago(25), disabled: false, activeSessions: 1 },
		{ ...SAM, kind: 'user', email: 'sam@example.com', source: 'oidc', ssoGroups: ['analytics-eng', 'finance-analysts'], createdAt: ago(days(95)), lastSeenAt: ago(190), disabled: false, activeSessions: 1 },
		{ ...JORDAN, kind: 'user', email: 'jordan@example.com', source: 'password', ssoGroups: [], createdAt: ago(days(40)), lastSeenAt: ago(days(3)), disabled: false, activeSessions: 0 },
		{ ...OPS_USER, kind: 'user', email: 'ops-oncall@example.com', source: 'oidc', ssoGroups: ['data-platform'], createdAt: ago(days(150)), lastSeenAt: ago(1.5), disabled: false, activeSessions: 3 },
		{ ...RILEY, kind: 'user', email: 'riley@example.com', source: 'oidc', ssoGroups: ['support-ops'], createdAt: ago(days(300)), lastSeenAt: ago(days(61)), disabled: true, activeSessions: 0 },
		{ ...CI_ACCOUNT, kind: 'user', email: 'ci@example.com', source: 'password', ssoGroups: [], createdAt: ago(days(200)), lastSeenAt: ago(42), disabled: false, activeSessions: 0 },
		{ ...REPORTING, kind: 'user', email: 'reporting@example.com', source: 'password', ssoGroups: [], createdAt: ago(days(120)), lastSeenAt: ago(300), disabled: false, activeSessions: 0 },
		{ ...MORGAN, kind: 'user', email: 'morgan@example.com', source: 'password', ssoGroups: [], createdAt: ago(days(12)), lastSeenAt: ago(days(2)), disabled: false, activeSessions: 0 }
	];

	const locationTokens: LocationToken[] = [
		{ id: 'ltok-1', locationId: LOCATION_SHOP, prefix: 'sqbl_3f9a', createdAt: ago(days(30)), createdBy: DEMO_USER, lastUsedAt: ago(0.2), revokedAt: null, state: 'active' },
		{ id: 'ltok-0', locationId: LOCATION_SHOP, prefix: 'sqbl_a210', createdAt: ago(days(210)), createdBy: DEMO_USER, lastUsedAt: ago(days(30)), revokedAt: ago(days(30)), state: 'revoked' },
		{ id: 'ltok-2', locationId: LOCATION_MARKETING, prefix: 'sqbl_7be4', createdAt: ago(days(120)), createdBy: DEMO_USER, lastUsedAt: ago(0.5), revokedAt: null, state: 'active' }
	];

	// ---- roles ----
	const builtIn = (name: BuiltInRole, description: string): RoleDefinition => ({
		name,
		source: 'built_in',
		definedIn: null,
		description,
		extends: null,
		grants: [{ nodes: ['*'], permissions: ROLE_CAPABILITIES[name] }],
		holders: 0,
		recentlyMatched: 0
	});
	const custom = (role: Pick<RoleDefinition, 'name' | 'source' | 'definedIn' | 'description' | 'extends' | 'grants'>): RoleDefinition => ({ ...role, holders: 0, recentlyMatched: 0 });
	const roles: RoleDefinition[] = [
		builtIn('viewer', 'See everything except SQL and sample rows.'),
		builtIn('operator', 'Run, cancel and rerun jobs; pause triggers.'),
		builtIn('developer', 'Operator, plus ad-hoc runs, full refreshes, plan previews, connection tests and sample rows.'),
		builtIn('admin', 'Everything, including people, roles, locations and the audit log.'),
		custom({
			name: 'support_viewer',
			source: 'server_config',
			definedIn: 'sqb-server.toml:31',
			description: 'Support team: see reporting models and their SQL.',
			extends: 'viewer',
			grants: [{ nodes: ['group:reporting'], permissions: ['view.sql'] }]
		}),
		custom({
			name: 'platform_on_call',
			source: 'server_config',
			definedIn: 'sqb-server.toml:38',
			description: 'Platform on-call: operate everything and check connections and plans.',
			extends: 'operator',
			grants: [{ nodes: ['*'], permissions: ['connection.test', 'plan.preview'] }]
		}),
		custom({
			name: 'finance_operator',
			source: 'project',
			definedIn: 'roles.toml:1',
			description: 'Finance analysts operate finance jobs.',
			extends: 'viewer',
			grants: [
				{ nodes: ['tag:finance'], permissions: ['job.run', 'run.cancel', 'view.sql'] },
				{ nodes: ['tag:finance,group:marts'], permissions: ['view.evidence'] }
			]
		}),
		custom({
			name: 'reporting_operator',
			source: 'project',
			definedIn: 'roles.toml:12',
			description: 'Operates the reporting group.',
			extends: 'viewer',
			grants: [{ nodes: ['group:reporting'], permissions: ['job.run', 'run.cancel'] }]
		})
	];

	const manual = (id: string, principal: Principal, role: string, locationId: string | null, minutesAgo: number, stale = false): RoleAssignment => ({
		id, principal, role, scope: { locationId }, source: 'manual', ssoGroup: null, definedIn: null, assignedBy: DEMO_USER, assignedAt: ago(minutesAgo), stale
	});
	const sso = (id: string, principal: Principal, role: string, locationId: string | null, group: string, minutesAgo: number): RoleAssignment => ({
		id, principal, role, scope: { locationId }, source: 'sso', ssoGroup: group, definedIn: null, assignedBy: null, assignedAt: ago(minutesAgo), stale: false
	});
	const people = [DEMO_USER, ALEX, SAM, JORDAN, OPS_USER, RILEY];
	const assignments: RoleAssignment[] = [
		{ ...manual('asg-1', DEMO_USER, role, null, days(210)), assignedBy: SYSTEM },
		...people.map((p, i): RoleAssignment => ({
			id: `asg-default-${p.name}`, principal: p, role: 'viewer', scope: { locationId: null }, source: 'built_in', ssoGroup: null,
			definedIn: 'sqb-server.toml:24', assignedBy: null, assignedAt: accounts[i].createdAt, stale: false
		})),
		sso('asg-2', ALEX, 'developer', LOCATION_SHOP_STAGING, 'analytics-eng', days(180)),
		manual('asg-3', ALEX, 'operator', LOCATION_SHOP, days(170)),
		sso('asg-4', SAM, 'developer', LOCATION_SHOP_STAGING, 'analytics-eng', days(95)),
		sso('asg-5', SAM, 'finance_operator', LOCATION_SHOP, 'finance-analysts', days(95)),
		manual('asg-12', JORDAN, 'reporting_operator', LOCATION_SHOP, days(5)),
		manual('asg-7', JORDAN, 'growth_analyst', LOCATION_SHOP, days(38), true),
		{ ...manual('asg-8', CI_ACCOUNT, 'operator', LOCATION_SHOP, days(200)), source: 'policy', definedIn: 'sqb-server.toml:61', assignedBy: null },
		manual('asg-9', REPORTING, 'viewer', LOCATION_MARKETING, days(120)),
		manual('asg-11', OPS_USER, 'operator', null, days(150)),
		sso('asg-13', OPS_USER, 'platform_on_call', null, 'data-platform', days(150)),
		sso('asg-10', RILEY, 'support_viewer', null, 'support-ops', days(300)),
		{ id: 'asg-default-morgan', principal: MORGAN, role: 'viewer', scope: { locationId: null }, source: 'built_in', ssoGroup: null, definedIn: 'sqb-server.toml:24', assignedBy: null, assignedAt: ago(days(12)), stale: false }
	];

	const ssoMappings: SsoMapping[] = [
		{ group: 'data-platform', role: 'platform_on_call', scope: { locationId: null }, definedIn: 'sqb-server.toml:47', membersSynced: 1, lastSyncedAt: ago(1.5) },
		{ group: 'analytics-eng', role: 'developer', scope: { locationId: LOCATION_SHOP_STAGING }, definedIn: 'sqb-server.toml:52', membersSynced: 2, lastSyncedAt: ago(25) },
		{ group: 'finance-analysts', role: 'finance_operator', scope: { locationId: LOCATION_SHOP }, definedIn: 'sqb-server.toml:57', membersSynced: 1, lastSyncedAt: ago(190) },
		{ group: 'support-ops', role: 'support_viewer', scope: { locationId: null }, definedIn: 'sqb-server.toml:62', membersSynced: 1, lastSyncedAt: ago(days(61)) },
		{ group: 'warehouse-admins', role: 'admin', scope: { locationId: null }, definedIn: 'sqb-server.toml:67', membersSynced: 0, lastSyncedAt: null }
	];

	// ---- audit ----
	let auditSeq = 0;
	const entry = (minutesAgo: number, e: Omit<AuditEntry, 'id' | 'at' | 'ip' | 'requestId' | 'decisionId'> & { ip?: string; decisionId?: string }): AuditEntry => {
		auditSeq += 1;
		return {
			id: `aud-${String(auditSeq).padStart(4, '0')}`,
			at: ago(minutesAgo),
			ip: e.ip ?? '10.0.4.17',
			requestId: `req-${randomHex(12)}`,
			decisionId: null,
			...e
		};
	};
	const shopProd = { locationId: LOCATION_SHOP };
	const auditEntries: AuditEntry[] = [
		entry(2, { actor: DEMO_USER, action: 'view.sql', outcome: 'allowed', scope: { ...shopProd, subject: 'chk-fo-unique' }, grantingRole: role, evidenceRead: false, summary: 'Read the SQL of unique(order_id)', before: null, after: null }),
		entry(18, { actor: SAM, action: 'view.evidence', outcome: 'allowed', scope: { ...shopProd, subject: 'fact_orders' }, grantingRole: 'finance_operator', evidenceRead: true, summary: 'Read sample rows of fact_orders', before: null, after: null, ip: '10.0.7.33' }),
		entry(26, { actor: JORDAN, action: 'job.run', outcome: 'denied', decisionId: 'dec-4k7q2m', scope: { ...shopProd, subject: 'daily_revenue' }, grantingRole: null, evidenceRead: false, summary: 'Denied: reporting_operator runs jobs on group:reporting only', before: null, after: null, ip: '10.0.9.4' }),
		entry(42, { actor: CI_ACCOUNT, action: 'job.run', outcome: 'allowed', scope: { ...shopProd, subject: 'checks_only' }, grantingRole: 'operator', evidenceRead: false, summary: 'Launched checks_only', before: null, after: 'run-c40e queued', ip: '10.0.2.8' }),
		entry(55, { actor: ALEX, action: 'trigger.toggle', outcome: 'allowed', scope: { ...shopProd, subject: 'revenue_refresh' }, grantingRole: 'operator', evidenceRead: false, summary: 'Paused revenue_refresh', before: 'running', after: 'paused', ip: '10.0.7.21' }),
		entry(70, { actor: ALEX, action: 'run.adhoc', outcome: 'denied', decisionId: 'dec-8h3n5w', scope: { ...shopProd, subject: 'daily_revenue+' }, grantingRole: null, evidenceRead: false, summary: 'Denied: operator doesn’t include ad-hoc runs in waffle-shop', before: null, after: null, ip: '10.0.7.21' }),
		entry(720, { actor: JORDAN, action: 'connection.test', outcome: 'denied', decisionId: 'dec-2p9x6r', scope: { ...shopProd, subject: 'prod' }, grantingRole: null, evidenceRead: false, summary: 'Denied: testing connections needs developer or above', before: null, after: null, ip: '10.0.9.4' }),
		entry(days(1) + 60, { actor: SAM, action: 'view.evidence', outcome: 'denied', decisionId: 'dec-6t1v8c', scope: { ...shopProd, subject: 'dim_customers' }, grantingRole: null, evidenceRead: false, summary: 'Denied: finance_operator shows sample rows only on tag:finance,group:marts', before: null, after: null, ip: '10.0.7.33' }),
		entry(days(2), { actor: DEMO_USER, action: 'location.manage', outcome: 'allowed', scope: { locationId: LOCATION_SHOP, subject: 'ltok-1' }, grantingRole: role, evidenceRead: false, summary: 'Rotated the location token', before: 'sqbl_a210', after: 'sqbl_3f9a' }),
		entry(days(4), { actor: DEMO_USER, action: 'run.rewrite_history', outcome: 'denied', decisionId: 'dec-5r2w9j', scope: { ...shopProd, subject: 'daily_revenue' }, grantingRole: null, evidenceRead: false, summary: 'Denied: no role allowed a full refresh of daily_revenue at the time', before: null, after: null }),
	];

	// ---- locations ----
	const publishTest = (minutesAgo: number, durationMs: number, message: string): ConnectionTest => ({
		outcome: 'ok',
		at: ago(minutesAgo),
		durationMs,
		trigger: 'publish',
		by: null,
		message
	});
	const loadError =
		"ImportError: cannot import name 'campaign_touches' from 'models.attribution' (orchestration/jobs.py, line 12)";
	type LocationExtras = Pick<LocationDetail, 'createdAt' | 'brokenDeployPolicy' | 'failedDeploy' | 'lastLoadError' | 'instances' | 'imageId' | 'warehouseConnection' | 'connectionTest' | 'poolCapWarnings' | 'missingSecrets' | 'verdict'>;
	const locationExtras: Record<string, LocationExtras> = {
		[LOCATION_SHOP]: {
			// What the server's verdict says of this location's mock state.
			verdict: { fact: 'schedule_overdue', stopsRuns: false },
			createdAt: ago(days(210)),
			brokenDeployPolicy: 'fallback',
			failedDeploy: null,
			lastLoadError: null,
			imageId: 'sha256:4be1c07d9a52',
			warehouseConnection: 'prod',
			// This mock server caps a pool below what a group asks for.
			poolCapWarnings: poolCapWarnings(),
			missingSecrets: [],
			connectionTest: publishTest(190, 820, 'Connected as TRANSFORMER to WAFFLE_SHOP; warehouse TRANSFORMING_WH available'),
			instances: [
				{ id: 'location-waffle-shop-7c2d', imageId: 'sha256:4be1c07d9a52', gitRevision: '7d2e41a', startedAt: ago(192), lastSeenAt: ago(0.2), state: 'live' },
				{ id: 'location-waffle-shop-1b90', imageId: 'sha256:ad37e9015b64', gitRevision: '5c1a9e2', startedAt: ago(days(3)), lastSeenAt: ago(193), state: 'gone' }
			]
		},
		// A deploy in progress: the new process is loading while the old one keeps running.
		[LOCATION_SHOP_STAGING]: {
			// What the server's verdict says of this location's mock state.
			verdict: { fact: 'cant_connect', stopsRuns: true },
			createdAt: ago(days(180)),
			brokenDeployPolicy: 'fallback',
			failedDeploy: null,
			lastLoadError: null,
			imageId: 'sha256:9f02b6e4c1a8',
			warehouseConnection: 'staging',
			poolCapWarnings: [],
			missingSecrets: [],
			connectionTest: publishTest(35, 760, 'Connected as TRANSFORMER to WAFFLE_SHOP_STAGING'),
			instances: [
				{ id: 'location-waffle-shop-staging-c7e3', imageId: 'sha256:61d0a4f7b2e9', gitRevision: 'e09a6c3', startedAt: ago(1), lastSeenAt: ago(0.1), state: 'live' },
				{ id: 'location-waffle-shop-staging-5a1f', imageId: 'sha256:9f02b6e4c1a8', gitRevision: 'b81c09e', startedAt: ago(36), lastSeenAt: ago(0.1), state: 'live' }
			]
		},
		[LOCATION_SHOP_DEV]: {
			// What the server's verdict says of this location's mock state.
			verdict: { fact: 'healthy', stopsRuns: false },
			createdAt: ago(days(14)),
			brokenDeployPolicy: 'queue',
			failedDeploy: null,
			lastLoadError: null,
			imageId: null,
			warehouseConnection: 'dev',
			poolCapWarnings: [],
			// The dev target lists export_bucket in allow_missing_secrets: nobody exports from a laptop.
			missingSecrets: [
				{
					provider: 'export_bucket',
					path: 'providers/storage.py',
					settings: [{ field: 'secret_access_key', variable: 'EXPORT_BUCKET_SECRET_ACCESS_KEY', line: 14 }],
					nodes: ['export_revenue_csv'],
					allowed: true
				}
			],
			connectionTest: publishTest(2, 12, 'Opened warehouse.duckdb'),
			instances: [{ id: 'location-waffle-shop-dev-local', imageId: 'local', gitRevision: 'b81c09e', startedAt: ago(30), lastSeenAt: ago(0.3), state: 'live' }]
		},
		[LOCATION_MARKETING]: {
			// What the server's verdict says of this location's mock state.
			verdict: { fact: 'not_checking_in', stopsRuns: true },
			createdAt: ago(days(120)),
			brokenDeployPolicy: 'fallback',
			failedDeploy: { gitRevision: '9c4b2d1', imageId: 'sha256:9c4b2d18e07f', attemptedAt: ago(48), error: loadError },
			lastLoadError: loadError,
			imageId: 'sha256:3e5f7aa20c19',
			warehouseConnection: 'prod',
			poolCapWarnings: [],
			missingSecrets: [],
			connectionTest: publishTest(1440, 140, 'Connected to analytics as sqb_builder'),
			instances: [
				{ id: 'location-marketing-analytics-03f6', imageId: 'sha256:3e5f7aa20c19', gitRevision: '3e5f7aa', startedAt: ago(days(1) + 30), lastSeenAt: ago(0.5), state: 'live' },
				{ id: 'location-marketing-analytics-e41a', imageId: 'sha256:9c4b2d18e07f', gitRevision: '9c4b2d1', startedAt: ago(48), lastSeenAt: ago(47), state: 'gone' }
			]
		}
	};

	// ---- connections ----
	const snowflakeSettings = (database: string): { settings: SettingField[]; values: Record<string, string | number | boolean> } => ({
		settings: [
			{ key: 'account', type: 'string', required: true, description: 'Account identifier' },
			{ key: 'database', type: 'string', required: true, description: 'Database the target builds into' },
			{ key: 'schema', type: 'string', default: 'ANALYTICS', description: 'Default schema' },
			{ key: 'warehouse', type: 'string', required: true, description: 'Compute warehouse' },
			{ key: 'role', type: 'string', default: 'TRANSFORMER', description: 'Session role' },
			{ key: 'threads', type: 'int', default: 8, min: 1, max: 64, description: 'Concurrent statements' },
			{ key: 'authenticator', type: 'enum', enum: ['snowflake', 'snowflake_jwt', 'externalbrowser'], default: 'snowflake_jwt', description: 'Authentication method' },
			{ key: 'private_key', type: 'secret', required: true, secretSource: 'env: SNOWFLAKE_PRIVATE_KEY', description: 'Key-pair private key' }
		],
		values: { account: 'example-account', database, warehouse: 'TRANSFORMING_WH' }
	});
	const warehouseByLocation: Record<string, MockWarehouse[]> = {
		[LOCATION_SHOP]: [
			{ name: 'prod', target: 'prod', adapter: 'snowflake', purpose: 'target', sourceFile: 'sqlbuild.toml', ...snowflakeSettings('WAFFLE_SHOP'), lastTest: locationExtras[LOCATION_SHOP].connectionTest },
			{
				name: 'prod_catalog',
				target: 'prod',
				adapter: 'snowflake',
				purpose: 'catalog',
				sourceFile: 'sqlbuild.toml',
				settings: snowflakeSettings('WAFFLE_SHOP').settings.map((f) => (f.key === 'role' ? { ...f, default: 'CATALOG_READER' } : f)),
				values: { account: 'example-account', database: 'WAFFLE_SHOP', warehouse: 'CATALOG_WH' },
				lastTest: null
			}
		],
		[LOCATION_SHOP_STAGING]: [
			{ name: 'staging', target: 'staging', adapter: 'snowflake', purpose: 'target', sourceFile: 'sqlbuild.toml', ...snowflakeSettings('WAFFLE_SHOP_STAGING'), lastTest: locationExtras[LOCATION_SHOP_STAGING].connectionTest }
		],
		[LOCATION_SHOP_DEV]: [
			{
				name: 'dev',
				target: 'dev',
				adapter: 'duckdb',
				purpose: 'target',
				sourceFile: 'sqlbuild.toml',
				settings: [
					{ key: 'path', type: 'string', required: true, description: 'Database file' },
					{ key: 'threads', type: 'int', default: 4, min: 1, max: 32, description: 'Concurrent statements' }
				],
				values: { path: 'warehouse.duckdb' },
				lastTest: locationExtras[LOCATION_SHOP_DEV].connectionTest
			}
		],
		[LOCATION_MARKETING]: [
			{
				name: 'prod',
				target: 'prod',
				adapter: 'postgres',
				purpose: 'target',
				sourceFile: 'sqlbuild.toml',
				settings: [
					{ key: 'host', type: 'string', required: true, description: 'Server host' },
					{ key: 'port', type: 'int', default: 5432, min: 1, max: 65535, description: 'Server port' },
					{ key: 'dbname', type: 'string', required: true, description: 'Database' },
					{ key: 'user', type: 'string', required: true, description: 'Login role' },
					{ key: 'password', type: 'secret', required: true, secretSource: 'env: PGPASSWORD', description: 'Login password' }
				],
				values: { host: 'db.example.com', dbname: 'analytics', user: 'sqb_builder' },
				lastTest: locationExtras[LOCATION_MARKETING].connectionTest
			}
		]
	};
	const setting = (name: string, type: string, env: string, description: string, extra: Partial<ProviderSetting> = {}): ProviderSetting => ({
		name,
		type,
		required: false,
		secret: type.includes('Secret'),
		env,
		description,
		missing: false,
		...extra
	});
	const providers: ProviderConnection[] = [
		{
			name: 'orders_api',
			className: 'providers.orders_api.OrdersApi',
			description: 'Partner orders API used by the raw orders loader.',
			sourceFile: 'providers/orders_api.py',
			settings: [
				setting('base_url', 'str', 'ORDERS_API_BASE_URL', 'API base URL', { required: true }),
				setting('page_size', 'int', 'ORDERS_API_PAGE_SIZE', 'Records per request'),
				setting('timeout_seconds', 'int', 'ORDERS_API_TIMEOUT_SECONDS', 'Request timeout'),
				setting('api_key', 'SecretStr', 'ORDERS_API_KEY', 'API key', { required: true })
			],
			usedBy: [{ kind: 'loader', name: 'raw__orders' }],
			nodes: ['raw__orders'],
			jobs: ['load_sources', 'nightly_all'],
			jobNodes: { load_sources: ['raw__orders'], nightly_all: ['raw__orders'] }
		},
		{
			name: 'export_bucket',
			className: 'providers.storage.ExportBucket',
			description: 'Object storage for CSV exports of reporting models.',
			sourceFile: 'providers/storage.py',
			settings: [
				setting('bucket', 'str', 'EXPORT_BUCKET_BUCKET', 'Bucket name', { required: true }),
				setting('prefix', 'str', 'EXPORT_BUCKET_PREFIX', 'Key prefix'),
				setting('region', 'str', 'EXPORT_BUCKET_REGION', 'Region', { required: true }),
				setting('compression', "Literal['none', 'gzip', 'zstd']", 'EXPORT_BUCKET_COMPRESSION', 'File compression'),
				setting('secret_access_key', 'SecretStr', 'EXPORT_BUCKET_SECRET_ACCESS_KEY', 'Access key secret', { required: true })
			],
			usedBy: [
				{ kind: 'asset', name: 'export_revenue_csv' },
				{ kind: 'sink', name: 'run_log_archive' }
			],
			nodes: ['export_revenue_csv'],
			jobs: ['revenue_refresh', 'reporting_exports'],
			jobNodes: { revenue_refresh: ['export_revenue_csv'], reporting_exports: ['export_revenue_csv'] }
		},
		{
			name: 'support_desk',
			className: 'providers.support_desk.SupportDesk',
			description: 'Support ticket system read by the tickets loader.',
			sourceFile: 'providers/support_desk.py',
			settings: [
				setting('base_url', 'str', 'SUPPORT_DESK_BASE_URL', 'API base URL', { required: true }),
				setting('include_closed', 'bool', 'SUPPORT_DESK_INCLUDE_CLOSED', 'Also load closed tickets'),
				setting('token', 'SecretStr', 'SUPPORT_DESK_TOKEN', 'Access token', { required: true })
			],
			usedBy: [{ kind: 'loader', name: 'raw__support_tickets' }],
			nodes: ['raw__support_tickets'],
			jobs: ['load_sources'],
			jobNodes: { load_sources: ['raw__support_tickets'] }
		},
		{
			name: 'chat_webhook',
			className: 'providers.chat.ChatWebhook',
			description: 'Incoming webhook of the team chat room.',
			sourceFile: 'providers/chat.py',
			settings: [
				setting('url', 'SecretStr', 'CHAT_WEBHOOK_URL', 'Webhook URL', { required: true, missing: true }),
				setting('timeout_seconds', 'int', 'CHAT_WEBHOOK_TIMEOUT_SECONDS', 'Request timeout')
			],
			usedBy: [],
			nodes: [],
			jobs: [],
			jobNodes: {}
		}
	];

	// ---- maintenance ----
	const migrations: MigrationEvent[] = [
		{ eventId: 'mig-5', targetName: 'prod', originModel: 'customer_status_v2', origin: relation('MARTS', 'CUSTOMER_STATUS_V2'), destinationModel: 'customer_status', destination: relation('MARTS', 'CUSTOMER_STATUS'), discovery: 'manual', decision: 'superseded_replace', runId: 'run-77b3', createdAt: ago(days(1) + 340) },
		{ eventId: 'mig-4', targetName: 'prod', originModel: 'activity_hourly', origin: relation('ANALYTICS', 'ACTIVITY_HOURLY'), destinationModel: 'hourly_activity_ctx', destination: relation('ANALYTICS', 'HOURLY_ACTIVITY_CTX'), discovery: 'manual', decision: 'redo', runId: 'run-e3f8', createdAt: ago(days(2)) },
		{ eventId: 'mig-3', targetName: 'prod', originModel: 'customer_segments', origin: relation('ANALYTICS', 'CUSTOMER_SEGMENTS'), destinationModel: 'customer_segments', destination: relation('MARTS', 'CUSTOMER_SEGMENTS'), discovery: 'manual', decision: 'migrate', runId: 'run-2b70', createdAt: ago(days(4)) },
		{ eventId: 'mig-2', targetName: 'prod', originModel: 'revenue_by_day', origin: relation('ANALYTICS', 'REVENUE_BY_DAY'), destinationModel: 'daily_revenue', destination: relation('ANALYTICS', 'DAILY_REVENUE'), discovery: 'manual', decision: 'migrate', runId: 'run-91cd', createdAt: ago(days(9)) },
		{ eventId: 'mig-1', targetName: 'prod', originModel: null, origin: relation('STAGING', 'STG_PAYMENT'), destinationModel: 'stg_payments', destination: relation('STAGING', 'STG_PAYMENTS'), discovery: 'automatic', decision: 'renamed', runId: 'run-77b3', createdAt: ago(days(20)) },
		{ eventId: 'mig-0', targetName: 'prod', originModel: 'orders_v1', origin: relation('ANALYTICS', 'ORDERS_V1'), destinationModel: 'fact_orders', destination: relation('ANALYTICS', 'FACT_ORDERS'), discovery: 'manual', decision: 'migrate', runId: 'run-c40e', createdAt: ago(days(41)) }
	];
	const step = (eventType: OldNameView['steps'][number]['eventType'], minutesAgo: number, runId: string) => ({ eventType, at: ago(minutesAgo), runId });
	const oldNameViews: OldNameView[] = [
		{
			migrationEventId: 'mig-5', destinationModel: 'customer_status', old: relation('MARTS', 'CUSTOMER_STATUS_V2'), new: relation('MARTS', 'CUSTOMER_STATUS'), retention: '30d',
			archiveName: '_SQB_ARCHIVE__20261027T010000Z__CUSTOMER_STATUS_V2', columnAliases: [], grantsCopied: 2, expiresAt: null,
			dropReason: 'Removed early on request (--drop-old-name-view)',
			steps: [step('required', days(1) + 340, 'run-77b3'), step('origin_archived', days(1) + 339, 'run-77b3'), step('view_created', days(1) + 339, 'run-77b3'), step('view_dropped', 600, 'run-0c7d')]
		},
		{
			migrationEventId: 'mig-4', destinationModel: 'hourly_activity_ctx', old: relation('ANALYTICS', 'ACTIVITY_HOURLY'), new: relation('ANALYTICS', 'HOURLY_ACTIVITY_CTX'), retention: 'false',
			archiveName: '_SQB_ARCHIVE__20261027T091500Z__ACTIVITY_HOURLY', columnAliases: [], grantsCopied: null, expiresAt: null, dropReason: null,
			steps: [step('required', days(2), 'run-e3f8'), step('origin_archived', days(2), 'run-e3f8')]
		},
		{
			migrationEventId: 'mig-3', destinationModel: 'customer_segments', old: relation('ANALYTICS', 'CUSTOMER_SEGMENTS'), new: relation('MARTS', 'CUSTOMER_SEGMENTS'), retention: '7d',
			archiveName: '_SQB_ARCHIVE__20261025T021200Z__CUSTOMER_SEGMENTS', columnAliases: [], grantsCopied: 1, expiresAt: ago(days(4) - days(7)), dropReason: null,
			steps: [step('required', days(4), 'run-2b70'), step('origin_archived', days(4), 'run-2b70'), step('view_created', days(4), 'run-2b70')]
		},
		{
			migrationEventId: 'mig-2', destinationModel: 'daily_revenue', old: relation('ANALYTICS', 'REVENUE_BY_DAY'), new: relation('ANALYTICS', 'DAILY_REVENUE'), retention: '30d',
			archiveName: '_SQB_ARCHIVE__20261020T021500Z__REVENUE_BY_DAY', columnAliases: [{ old: 'amount', new: 'revenue' }, { old: 'day', new: 'revenue_date' }], grantsCopied: 3,
			expiresAt: ago(days(9) - days(30)), dropReason: null,
			steps: [step('required', days(9), 'run-91cd'), step('origin_archived', days(9), 'run-91cd'), step('view_created', days(9), 'run-91cd')]
		},
		{
			migrationEventId: 'mig-0', destinationModel: 'fact_orders', old: relation('ANALYTICS', 'ORDERS_V1'), new: relation('ANALYTICS', 'FACT_ORDERS'), retention: '30d',
			archiveName: '_SQB_ARCHIVE__20260918T020000Z__ORDERS_V1', columnAliases: [{ old: 'order_total', new: 'amount' }], grantsCopied: 4, expiresAt: ago(days(11)), dropReason: 'Removed at its end date',
			steps: [step('required', days(41), 'run-c40e'), step('origin_archived', days(41), 'run-c40e'), step('view_created', days(41), 'run-c40e'), step('view_dropped', days(10), 'run-jan-8b1')]
		},
		{
			migrationEventId: 'mig-6', destinationModel: 'weekly_orders', old: relation('MARTS', 'ORDERS_WEEKLY'), new: relation('MARTS', 'WEEKLY_ORDERS'), retention: '14d',
			archiveName: '_SQB_ARCHIVE__20261012T020000Z__ORDERS_WEEKLY', columnAliases: [], grantsCopied: 0, expiresAt: ago(days(3)), dropReason: null,
			steps: [step('required', days(17), 'run-1a05'), step('origin_archived', days(17), 'run-1a05'), step('view_created', days(17), 'run-1a05')]
		}
	];
	migrations.push({ eventId: 'mig-6', targetName: 'prod', originModel: 'orders_weekly', origin: relation('MARTS', 'ORDERS_WEEKLY'), destinationModel: 'weekly_orders', destination: relation('MARTS', 'WEEKLY_ORDERS'), discovery: 'automatic', decision: 'migrate', runId: 'run-1a05', createdAt: ago(days(17)) });
	migrations.sort((a, b) => b.createdAt.localeCompare(a.createdAt));

	const janitor = (id: string, eventType: 'archive' | 'delete', minutesAgo: number, schema: string, type: 'table' | 'view' | null, original: string | null, archive: string, archivedMinutesAgo: number, runId: string): JanitorEvent => ({
		eventId: id,
		eventType,
		occurredAt: ago(minutesAgo),
		runId,
		relationSchema: schema,
		relationType: type,
		originalQualifiedName: original,
		archiveQualifiedName: archive,
		archivedAt: ago(archivedMinutesAgo)
	});
	const janitorEvents: JanitorEvent[] = [
		janitor('jan-9', 'archive', days(1) + 120, 'ANALYTICS', 'table', 'WAFFLE_SHOP.ANALYTICS.LEGACY_ORDER_ITEMS', 'WAFFLE_SHOP.ANALYTICS._SQB_ARCHIVE__20261028T040000Z__LEGACY_ORDER_ITEMS', days(1) + 120, 'run-jan-9c3'),
		janitor('jan-8', 'archive', days(1) + 120, 'MARTS', 'view', 'WAFFLE_SHOP.MARTS.CUSTOMER_COHORTS_OLD', 'WAFFLE_SHOP.MARTS._SQB_ARCHIVE__20261028T040000Z__CUSTOMER_COHORTS_OLD', days(1) + 120, 'run-jan-9c3'),
		janitor('jan-7', 'delete', days(1) + 121, 'ANALYTICS', 'table', 'WAFFLE_SHOP.ANALYTICS.PROMO_CODES_2025', 'WAFFLE_SHOP.ANALYTICS._SQB_ARCHIVE__20261013T040000Z__PROMO_CODES_2025', days(16), 'run-jan-9c3'),
		janitor('jan-6', 'delete', days(1) + 121, 'ANALYTICS', null, null, 'WAFFLE_SHOP.ANALYTICS._SQB_ARCHIVE__20261012T091500Z__STG__A1B2C3', days(17), 'run-jan-9c3'),
		janitor('jan-5', 'delete', days(10), 'ANALYTICS', 'table', 'WAFFLE_SHOP.ANALYTICS.ORDERS_V1', 'WAFFLE_SHOP.ANALYTICS._SQB_ARCHIVE__20260918T020000Z__ORDERS_V1', days(41), 'run-jan-8b1'),
		janitor('jan-4', 'archive', days(16), 'ANALYTICS', 'table', 'WAFFLE_SHOP.ANALYTICS.PROMO_CODES_2025', 'WAFFLE_SHOP.ANALYTICS._SQB_ARCHIVE__20261013T040000Z__PROMO_CODES_2025', days(16), 'run-jan-6d0'),
		janitor('jan-3', 'archive', days(16), 'STAGING', 'view', 'WAFFLE_SHOP.STAGING.STG_COUPONS', 'WAFFLE_SHOP.STAGING._SQB_ARCHIVE__20261013T040000Z__STG_COUPONS', days(16), 'run-jan-6d0')
	];

	return { accounts, locationTokens, roles, assignments, ssoMappings, auditEntries, locationExtras, warehouseByLocation, providers, migrations, oldNameViews, janitorEvents };
}

/** How the platform-event sensor (see `platform_health_webhook` in operate.ts) handled an event. */
function reaction(outcome: PlatformEventReaction['outcome'], sequence: number | null, attempts: number, at: string | null): PlatformEventReaction {
	return {
		triggerId: triggerId('platform_health_webhook'),
		triggerName: 'platform_health_webhook',
		locationId: LOCATION_SHOP,
		outcome,
		evaluationId: sequence === null ? null : `eval-platform-health-webhook-${sequence}`,
		attempts,
		at
	};
}

/** Enrichment of the shared platform event fixtures, by event ID. */
function eventDetails(now: number): Record<string, Pick<PlatformEventRecord, 'resolvedAt' | 'links' | 'reactions' | 'payload'>> {
	const ago = (minutes: number) => new Date(now - minutes * MIN).toISOString();
	const shop = { locationId: LOCATION_SHOP };
	return {
		'pe-1': { resolvedAt: null, links: [{ kind: 'location', id: LOCATION_MARKETING }], reactions: [reaction('consumed', 75, 1, ago(48))], payload: { failed_revision: '9c4b2d1', running_revision: '3e5f7aa', policy: 'fallback' } },
		'pe-2': { resolvedAt: null, links: [{ kind: 'trigger', id: triggerId('segments_hourly'), name: 'segments_hourly', ...shop }], reactions: [reaction('consumed', 77, 2, ago(11.5))], payload: { trigger: 'segments_hourly', scheduled_for: ago(12), overdue_by: '12m' } },
		'pe-3': { resolvedAt: ago(1), links: [], reactions: [], payload: { interval: '60s' } },
		'pe-4': { resolvedAt: null, links: [], reactions: [reaction('pending', null, 0, null)], payload: { last_holder: 'sqb-server-1', lease_expired_at: ago(2) } },
		'pe-5': { resolvedAt: null, links: [{ kind: 'job', key: 'revenue_refresh', ...shop }, { kind: 'run', id: 'run-a7c1', ...shop }], reactions: [reaction('pending', null, 0, null)], payload: { job: 'revenue_refresh', attempts: '3', error: 'image pull error' } },
		'pe-6': {
			resolvedAt: null,
			links: [{ kind: 'location', id: LOCATION_SHOP_STAGING }],
			reactions: [],
			payload: { table: '_sqlbuild_janitor_events', error: 'Insufficient privileges to read schema ARCHIVE: the catalog connection role lacks USAGE', last_synced: ago(95) }
		}
	};
}

function historicalEvents(now: number): PlatformEventRecord[] {
	const ago = (minutes: number) => new Date(now - minutes * MIN).toISOString();
	const shop = { locationId: LOCATION_SHOP };
	return [
		{ id: 'pe-h3', stopsRuns: false, kind: 'launch_failed', severity: 'critical', occurredAt: ago(1500), active: false, locationId: LOCATION_SHOP, subject: 'activity_microbatch', message: 'A run of activity_microbatch stopped reporting in and was marked failed.', resolvedAt: ago(1490), links: [{ kind: 'job', key: 'activity_microbatch', ...shop }, { kind: 'run', id: 'run-e3f8', ...shop }], reactions: [reaction('consumed', 52, 1, ago(1499))], payload: { job: 'activity_microbatch', attempts: '1', error: 'worker lost' } },
		{ id: 'pe-h2', stopsRuns: false, kind: 'scheduler_no_leader', severity: 'critical', occurredAt: ago(2 * 1440 + 30), active: false, locationId: null, subject: null, message: 'No server ran the scheduler for 41s while a server restarted.', resolvedAt: ago(2 * 1440 + 29), links: [], reactions: [reaction('consumed', 41, 1, ago(2 * 1440 + 29))], payload: { last_holder: 'sqb-server-2', lease_expired_at: ago(2 * 1440 + 30) } },
		{ id: 'pe-h4', stopsRuns: false, kind: 'connection_test_failed', severity: 'warning', occurredAt: ago(2 * 1440 + 400), active: false, locationId: LOCATION_MARKETING, subject: 'prod', message: 'The warehouse connection test after publishing failed: password authentication failed for user sqb_builder.', resolvedAt: ago(2 * 1440 + 380), links: [{ kind: 'location', id: LOCATION_MARKETING }], reactions: [], payload: { connection: 'prod', trigger: 'publish', error: 'password authentication failed' } },
		{ id: 'pe-h1', stopsRuns: false, kind: 'tick_overdue', severity: 'warning', occurredAt: ago(3 * 1440), active: false, locationId: LOCATION_SHOP, subject: 'core_build', message: 'The core_build schedule started 4 minutes late.', resolvedAt: ago(3 * 1440 - 4), links: [{ kind: 'trigger', id: triggerId('core_build'), name: 'core_build', ...shop }], reactions: [reaction('consumed', 33, 1, ago(3 * 1440 - 1))], payload: { trigger: 'core_build', scheduled_for: ago(3 * 1440), overdue_by: '4m' } }
	];
}

/** Mock implementation of `PlatformApi`, delegated to by `MockApiClient`. */
export class MockPlatformApi implements PlatformApi {
	readonly #ctx: MockPlatformContext;
	readonly #data: ReturnType<typeof createPlatformFixtures>;
	readonly #connectionTests = new Map<string, ConnectionTest>();

	readonly #serviceAccounts: ServiceAccount[];

	constructor(ctx: MockPlatformContext) {
		this.#ctx = ctx;
		this.#data = createPlatformFixtures(ctx.now, ctx.role);
		this.#serviceAccounts = serviceAccountFixtures(ctx.now, ctx.serviceAccounts);
		if (ctx.serviceAccounts === 'default') this.#data.auditEntries.push(...serviceAccountAudit(ctx.now));
	}

	/** Records an audited read of check evidence (`view.evidence`). */
	recordEvidenceRead(scope: Scope, subject: string, summary: string): void {
		this.#audit('view.evidence', { ...scope, subject }, summary);
		this.#data.auditEntries[this.#data.auditEntries.length - 1].evidenceRead = true;
	}

	/** Records an audited read of a check's SQL (`view.sql`). */
	recordSqlRead(scope: Scope, subject: string, summary: string): void {
		this.#audit('view.sql', { ...scope, subject }, summary);
	}

	// ---- health ----

	/** Every part working; a browser test fakes an outage through the server client instead. */
	async readHealth(): Promise<ServerHealth> {
		const { now } = this.#ctx;
		const at = new Date(now).toISOString();
		const started = new Date(now - 2 * 1440 * MIN).toISOString();
		const healthy = (component: HealthComponent['component'], name: string, locationId: string | null = null): HealthComponent => ({
			component, name, locationId, status: 'healthy', since: started, reason: null, case: null, lastSuccess: at, lastFailure: null
		});
		return this.#ctx.reply({
			status: 'healthy',
			checkedAt: at,
			retrySeconds: 10,
			server: { version: this.#ctx.serverVersion, startedAt: started, uptimeSeconds: 2 * 86_400 },
			components: [
				healthy('server', 'Server'),
				healthy('control_database', 'Control database'),
				healthy('scheduler', 'Scheduler'),
				...this.#ctx.locations.map((l) => healthy('location', l.name, l.id))
			]
		});
	}

	async readHealthDetails(): Promise<HealthComponentDetails[]> {
		return this.#ctx.reply([{ component: 'control_database', locationId: null, host: 'control-db.internal:5432', errorChain: [], requestIds: [] }]);
	}

	async platformHealth(): Promise<PlatformHealth> {
		const { now, events } = this.#ctx;
		const ago = (minutes: number) => new Date(now - minutes * MIN).toISOString();
		const ahead = (seconds: number) => new Date(Date.now() + seconds * 1000).toISOString();
		// The heartbeat fires every minute; the mock reports the latest one.
		const beat = new Date(Date.now() - ((Date.now() - now + 37_000) % 60_000)).toISOString();
		const noLeader = events === 'all';
		const failing = events === 'all';
		return this.#ctx.reply({
			scheduler: {
				lease: noLeader ? null : { holder: 'sqb-server-1', acquiredAt: ago(2 * 1440 + 29), renewedAt: new Date(Date.now() - 4000).toISOString(), expiresAt: ahead(26) },
				instances: [
					{ instanceId: 'sqb-server-1', version: this.#ctx.serverVersion, schedulerEnabled: true, startedAt: ago(2 * 1440 + 31), lastSeenAt: noLeader ? ago(3) : ago(0.05) },
					{ instanceId: 'sqb-server-2', version: this.#ctx.serverVersion, schedulerEnabled: true, startedAt: ago(2 * 1440 + 28), lastSeenAt: ago(0.1) },
					{ instanceId: 'sqb-server-api-1', version: this.#ctx.serverVersion, schedulerEnabled: false, startedAt: ago(5 * 1440), lastSeenAt: ago(0.1) }
				]
			},
			heartbeat: { intervalSeconds: 60, lastEmittedAt: beat },
			sink: {
				kind: 'webhook',
				destinationSource: 'env: SQB_EVENT_SINK_URL',
				eventKinds: [],
				lastDeliveredAt: failing ? ago(7) : beat,
				lastAttemptAt: beat,
				pendingEvents: failing ? 6 : 0,
				consecutiveFailures: failing ? 4 : 0,
				lastError: failing ? 'HTTP 503 Service Unavailable from the sink endpoint' : null
			}
		});
	}

	async listPlatformEventHistory(query: PlatformEventQuery = {}): Promise<PlatformEventRecord[]> {
		const details = eventDetails(this.#ctx.now);
		const current: PlatformEventRecord[] = this.#ctx.platformEvents().map((event) => ({
			...event,
			...(details[event.id] ?? { resolvedAt: null, links: [], reactions: [], payload: {} })
		}));
		let events = [...current, ...historicalEvents(this.#ctx.now)];
		if (query.kinds?.length) events = events.filter((e) => query.kinds!.includes(e.kind));
		else if (!query.includeHeartbeats) events = events.filter((e) => e.kind !== 'heartbeat');
		if (query.locationId !== undefined) events = events.filter((e) => e.locationId === query.locationId);
		if (query.activeOnly) events = events.filter((e) => e.active);
		events.sort((a, b) => b.occurredAt.localeCompare(a.occurredAt));
		if (query.limit) events = events.slice(0, query.limit);
		return this.#ctx.reply(events);
	}

	// ---- locations ----

	async listLocations(): Promise<LocationSummary[]> {
		const details = this.#ctx.locations.map((l) => this.#locationDetail(l));
		return this.#ctx.reply(
			details.map((d) => ({
				id: d.id,
				name: d.name,
				health: d.health,
				brokenDeployPolicy: d.brokenDeployPolicy,
				failedDeploy: d.failedDeploy,
				activeProblems: this.#ctx.platformEvents().filter((e) => e.active && e.locationId === d.id && e.kind !== 'heartbeat').length,
				liveInstances: d.instances.filter((i) => i.state === 'live').length,
				lastSeenAt: d.instances.map((i) => i.lastSeenAt).sort().at(-1) ?? null,
				target: d.target,
				snapshot: d.snapshot,
				connectionTest: d.connectionTest,
				verdict: d.verdict
			}))
		);
	}

	async getLocation(locationId: string): Promise<LocationDetail | null> {
		const location = this.#ctx.locations.find((l) => l.id === locationId);
		return this.#ctx.reply(location ? this.#locationDetail(location) : null);
	}

	async testConnection(scope: Scope, connection: string): Promise<ConnectionTest> {
		this.#require('connection.test');
		const conn = this.#warehouse(scope).find((c) => c.name === connection);
		if (!conn) throw new ApiError(`Unknown connection ${connection}`, 404);
		const started = Date.now();
		await new Promise((resolve) => setTimeout(resolve, 900));
		const result: ConnectionTest = {
			outcome: 'ok',
			at: new Date().toISOString(),
			durationMs: Date.now() - started,
			trigger: 'manual',
			by: this.#ctx.user,
			message: conn.adapter === 'duckdb' ? `Opened ${conn.values.path}` : `Connected to ${conn.values.database ?? conn.values.dbname} (sqb debug: all checks passed)`
		};
		this.#connectionTests.set(`${scope.locationId}/${connection}`, result);
		this.#audit('connection.test', { ...scope, subject: connection }, `Tested connection ${connection} (${result.outcome})`);
		return this.#ctx.reply(result);
	}

	async listLocationTokens(locationId: string): Promise<LocationToken[]> {
		this.#require('location.manage');
		return this.#ctx.reply(structuredClone(this.#data.locationTokens.filter((t) => t.locationId === locationId)));
	}

	async createLocationToken(locationId: string): Promise<IssuedToken<LocationToken>> {
		this.#require('location.manage');
		if (!this.#ctx.locations.some((l) => l.id === locationId)) throw new ApiError('Unknown location', 404);
		const issued = this.#issueLocationToken(locationId);
		this.#audit('location.manage', { locationId, subject: issued.token.id }, 'Created a location token', null, issued.token.prefix);
		return this.#ctx.reply(issued);
	}

	async rotateLocationToken(tokenId: string): Promise<IssuedToken<LocationToken>> {
		this.#require('location.manage');
		const old = this.#data.locationTokens.find((t) => t.id === tokenId && t.state === 'active');
		if (!old) throw new ApiError('Token not found or not active', 404);
		old.state = 'revoked';
		old.revokedAt = new Date().toISOString();
		const issued = this.#issueLocationToken(old.locationId);
		this.#audit('location.manage', { locationId: old.locationId, subject: issued.token.id }, 'Rotated the location token', old.prefix, issued.token.prefix);
		return this.#ctx.reply(issued);
	}

	async revokeLocationToken(tokenId: string): Promise<LocationToken> {
		this.#require('location.manage');
		const token = this.#data.locationTokens.find((t) => t.id === tokenId && t.state === 'active');
		if (!token) throw new ApiError('Token not found or not active', 404);
		token.state = 'revoked';
		token.revokedAt = new Date().toISOString();
		this.#audit('location.manage', { locationId: token.locationId, subject: token.id }, 'Revoked a location token', token.prefix, null);
		return this.#ctx.reply(structuredClone(token));
	}

	// ---- connections ----

	async listWarehouseConnections(): Promise<WarehouseConnection[]> {
		const synced = new Date(Date.now() - 4 * 60_000).toISOString();
		// The 14 tables a location mirrors; Marketing's statistics read times out and its last check failed.
		const tableNames = ['audit_results', 'catalog', 'column_migrations', 'consumption', 'fingerprints', 'freshness', 'janitor_events', 'microbatches', 'migrations', 'node_results', 'observations', 'old_name_views', 'resource_costs', 'statistics'];
		const failedAt = new Date(Date.now() - 2 * 60_000).toISOString();
		const lastGood = new Date(Date.now() - 3 * 3_600_000).toISOString();
		const connections = this.#ctx.locations.flatMap((l) =>
			this.#warehouse({ locationId: l.id })
				.filter((c) => c.purpose === 'target')
				.map((c) => {
					const broken = l.id === LOCATION_MARKETING;
					const failedTest: ConnectionTest = { outcome: 'failed', at: failedAt, durationMs: 30_000, trigger: 'manual', by: null, message: 'Connection to db.example.com:5432 timed out after 30 s' };
					return {
						id: l.id,
						location: l.name,
						target: c.target,
						// Shows the page as it will look once locations publish their settings and the sync schedule.
						details: mockConnectionDetails(c),
						stateLocation: { database: typeof c.values.database === 'string' ? c.values.database : null, schema: 'sqlbuild' },
						lastTest: this.#connectionTests.get(`${l.id}/${c.name}`) ?? (broken ? failedTest : c.lastTest),
						nextSyncAt: new Date(Date.now() + 26 * 60_000).toISOString(),
						halted: false,
						tables: tableNames.map((table, i) =>
							broken && table === 'statistics'
								? { table, at: failedAt, recordsSent: 0, elapsedMs: 30_000, failure: 'Failed while reading the warehouse: no reply within 30 s, on a page of 100 relations', error: 'canceling statement due to statement timeout', waiting: false, lastSyncedAt: lastGood, mirroredTotal: 21_400 }
								: { table, at: synced, recordsSent: 12 * ((i % 5) + 1), elapsedMs: 180 + 40 * (i % 6), failure: null, error: null, waiting: false, lastSyncedAt: synced, mirroredTotal: 1_200 * ((i * 7) % 13 + 1) }
						)
					};
				})
		);
		return this.#ctx.reply(structuredClone(connections));
	}

	async listProviders(scope: Scope): Promise<ProviderConnection[]> {
		return this.#ctx.reply(structuredClone(SHOP_LOCATIONS.includes(scope.locationId) ? this.#data.providers : []));
	}

	// ---- maintenance ----

	async maintenanceHistory(scope: Scope): Promise<MaintenanceHistory> {
		if (scope.locationId !== LOCATION_SHOP && scope.locationId !== LOCATION_SHOP_STAGING) {
			return this.#ctx.reply({ migrations: [], oldNameViews: [], janitorEvents: [] });
		}
		const { migrations, oldNameViews, janitorEvents } = this.#data;
		const target = this.#ctx.locations.find((l) => l.id === scope.locationId)?.target.name ?? '';
		const retarget = <T extends { targetName: string }>(rows: T[]) => rows.map((r) => ({ ...r, targetName: target }));
		return this.#ctx.reply(structuredClone({ migrations: retarget(migrations), oldNameViews, janitorEvents }));
	}

	// ---- people ----

	async listAccounts(): Promise<Account[]> {
		this.#require('user.manage');
		return this.#ctx.reply(structuredClone(this.#data.accounts));
	}

	async disableAccount(name: string): Promise<Account> {
		this.#require('user.manage');
		const account = this.#data.accounts.find((a) => a.name === name);
		if (!account) throw new ApiError(`Unknown account ${name}`, 404);
		if (account.name === this.#ctx.user.name) throw new ApiError("You can't disable your own account", 409);
		if (account.disabled) throw new ApiError(`${name} is already disabled`, 409);
		const sessions = account.activeSessions;
		account.disabled = true;
		account.activeSessions = 0;
		const revoked = sessions === 1 ? '1 session' : `${sessions} sessions`;
		this.#audit('user.manage', { locationId: null, subject: name }, `Disabled ${name} and revoked ${revoked}`, 'active', 'disabled');
		return this.#ctx.reply(structuredClone(account));
	}

	async enableAccount(name: string): Promise<Account> {
		this.#require('user.manage');
		const account = this.#data.accounts.find((a) => a.name === name);
		if (!account) throw new ApiError(`Unknown account ${name}`, 404);
		if (!account.disabled) throw new ApiError(`${name} is already active`, 409);
		account.disabled = false;
		this.#audit('user.manage', { locationId: null, subject: name }, `Enabled ${name}`, 'disabled', 'active');
		return this.#ctx.reply(structuredClone(account));
	}

	async createPasswordAccount(request: NewPasswordAccount): Promise<Account> {
		if (this.#ctx.authMode !== 'password') throw new ApiError('Not found', 404);
		this.#require('user.manage');
		if (request.role) this.#require('role.assign');
		const name = request.name.trim();
		if (!name) throw new ApiError('principal name is required', 400);
		if (this.#data.accounts.some((a) => a.name === name)) throw new ApiError(`a person named ${name} already exists`, 400);
		if ([...request.password].length < 12) throw new ApiError('password must contain at least 12 characters and at most 1024 UTF-8 bytes', 400);
		const account: Account = {
			kind: 'user',
			name,
			displayName: name,
			email: null,
			source: 'password',
			ssoGroups: [],
			createdAt: new Date().toISOString(),
			lastSeenAt: null,
			disabled: false,
			activeSessions: 0
		};
		this.#data.accounts.push(account);
		this.#audit('user.manage', { locationId: null, subject: name }, `Added ${name}, who signs in with a password`, null, 'active');
		if (request.role) await this.createRoleAssignment({ principal: name, role: request.role, scope: { locationId: null } });
		return this.#ctx.reply(structuredClone(account));
	}

	// ---- roles ----

	async listRoles(locationId: string): Promise<RoleDefinition[]> {
		this.#require('role.assign');
		const roles = this.#data.roles.filter((r) => roleAvailableAt(r, locationId)).map((r) => this.#withCounts(r));
		return this.#ctx.reply(structuredClone(roles));
	}

	async getRole(locationId: string, name: string): Promise<RoleDetail | null> {
		this.#require('role.assign');
		const role = this.#data.roles.find((r) => r.name === name && roleAvailableAt(r, locationId));
		if (!role) return this.#ctx.reply(null);
		const detail: RoleDetail = {
			...this.#withCounts(role),
			baseGrants: baseGrantsOf(role),
			selectors: selectorMatches(role),
			assignments: this.#allAssignments().filter((a) => a.role === role.name),
			definition: definitionText(role)
		};
		return this.#ctx.reply(structuredClone(detail));
	}

	async listRoleAssignments(): Promise<RoleAssignment[]> {
		this.#require('role.assign');
		return this.#ctx.reply(structuredClone(this.#allAssignments()));
	}

	/** People's assignments and each service account's one role everywhere, as the server lists them. */
	#allAssignments(): RoleAssignment[] {
		const services: RoleAssignment[] = this.#serviceAccounts.flatMap((a) =>
			a.role
				? [{ id: `sa-role-${a.name}`, principal: { kind: 'service', name: a.name, displayName: a.name }, role: a.role, scope: { locationId: null }, source: 'manual', ssoGroup: null, definedIn: null, assignedBy: null, assignedAt: a.createdAt, stale: false }]
				: []
		);
		return [...this.#data.assignments, ...services];
	}

	async createRoleAssignment(request: RoleAssignmentRequest): Promise<RoleAssignment> {
		this.#require('role.assign');
		const principal = this.#data.accounts.find((a) => a.name === request.principal);
		if (!principal) throw new ApiError(`Unknown account ${request.principal}`, 404);
		const role = this.#data.roles.find((r) => r.name === request.role);
		if (!role) throw new ApiError(`Unknown role ${request.role}`, 404);
		const locationIds = request.scope.locationId === null ? this.#ctx.locations.map((l) => l.id) : [request.scope.locationId];
		if (request.scope.locationId !== null && !roleAvailableAt(role, request.scope.locationId)) {
			throw new ApiError(`${role.name} isn't defined in ${this.#locationName(request.scope.locationId)}: it comes from another project's policy file`, 422);
		}
		const duplicate = this.#data.assignments.some(
			(a) => a.principal.name === principal.name && a.role === request.role && a.scope.locationId === request.scope.locationId && a.source === 'manual'
		);
		if (duplicate) throw new ApiError('That assignment already exists', 409);
		const missing = missingForGrant(this.#access(), this.#ctx.user.name, role, locationIds);
		if (missing.length) {
			const m = missing[0];
			const more = missing.length > 1 ? ` (and ${missing.length - 1} more)` : '';
			throw new ApiError(
				`You can only give roles you hold. ${role.name} includes ${m.action} (${plainAction(m.action)}) on ${m.selector ?? 'every node'} in ${this.#locationName(m.locationId)}, which you don't have${more}.`,
				403
			);
		}
		const assignment: RoleAssignment = {
			id: `asg-${randomHex(6)}`,
			principal: { kind: principal.kind, name: principal.name, displayName: principal.displayName },
			role: request.role,
			scope: request.scope,
			source: 'manual',
			ssoGroup: null,
			definedIn: null,
			assignedBy: this.#ctx.user,
			assignedAt: new Date().toISOString(),
			stale: false
		};
		this.#data.assignments.push(assignment);
		this.#audit('role.assign', { ...request.scope, subject: principal.name }, `Gave ${request.role} to ${principal.name}`, null, request.role);
		return this.#ctx.reply(structuredClone(assignment));
	}

	async deleteRoleAssignment(assignmentId: string): Promise<void> {
		this.#require('role.assign');
		const index = this.#data.assignments.findIndex((a) => a.id === assignmentId);
		if (index < 0) throw new ApiError('Assignment not found', 404);
		const assignment = this.#data.assignments[index];
		if (assignment.source === 'sso') throw new ApiError(`This comes from the SSO group ${assignment.ssoGroup}; change the group mapping in the server config`, 409);
		if (assignment.source === 'policy') throw new ApiError(`This is set in ${assignment.definedIn}; change it there`, 409);
		if (assignment.source === 'built_in') throw new ApiError('Everyone who signs in gets this default role; change default_role in the server config', 409);
		// As the server does, the last enabled admin can't be demoted.
		const enabled = new Set(this.#data.accounts.filter((a) => !a.disabled).map((a) => a.name));
		const admins = new Set(this.#data.assignments.filter((a) => a.role === 'admin' && a.scope.locationId === null && !a.stale && enabled.has(a.principal.name)).map((a) => a.principal.name));
		if (assignment.role === 'admin' && assignment.scope.locationId === null && admins.size === 1 && admins.has(assignment.principal.name)) {
			throw new ApiError("The last admin can't be demoted; make someone else an admin first", 409);
		}
		const ownAdmin = this.#data.assignments.filter((a) => a.principal.name === this.#ctx.user.name && a.role === 'admin' && !a.stale);
		if (assignment.principal.name === this.#ctx.user.name && assignment.role === 'admin' && ownAdmin.length <= 1) {
			const scope = { ...assignment.scope, subject: assignment.principal.name };
			this.#audit('role.assign', scope, `Refused removing ${assignment.principal.name}'s last admin assignment`, 'admin', 'admin', 'denied');
			throw new ApiError("You can't remove your own last admin role: you would lose administration immediately. Ask another admin to remove it.", 409);
		}
		this.#data.assignments.splice(index, 1);
		this.#audit('role.assign', { ...assignment.scope, subject: assignment.principal.name }, `Removed ${assignment.role} from ${assignment.principal.name}`, assignment.role, null);
		return this.#ctx.reply(undefined);
	}

	async listSsoMappings(): Promise<SsoMapping[]> {
		this.#require('role.assign');
		return this.#ctx.reply(structuredClone(this.#data.ssoMappings));
	}


	// ---- service accounts ----

	async listServiceAccounts(): Promise<ServiceAccount[]> {
		if (!this.#can('user.manage') && !this.#can('role.assign')) throw new ApiError('Missing permission: user.manage or role.assign', 403);
		const now = new Date().toISOString();
		for (const account of this.#serviceAccounts) account.keys = account.keys.filter((k) => !k.expiresAt || k.expiresAt > now);
		return this.#ctx.reply(structuredClone(this.#serviceAccounts));
	}

	async createServiceAccount(request: NewServiceAccount): Promise<IssuedToken<ServiceAccount>> {
		this.#require('user.manage');
		this.#require('role.assign');
		const name = request.name.trim();
		if (!/^[a-z][a-z0-9_-]{1,62}$/.test(name)) throw new ApiError('A name is 2 to 63 lowercase letters, digits, - or _, starting with a letter', 400);
		if (this.#serviceAccounts.some((a) => a.name === name) || this.#data.accounts.some((a) => a.name === name)) throw new ApiError(`${name} is already taken by a person or service account`, 400);
		const issued = newServiceKey();
		const at = new Date().toISOString();
		const account: ServiceAccount = {
			kind: 'service',
			name,
			displayName: name,
			description: request.description?.trim() || null,
			role: request.role,
			createdAt: at,
			createdBy: this.#ctx.user.name,
			lastUsedAt: null,
			disabled: false,
			keys: [{ id: `sak-${randomHex(6)}`, prefix: issued.prefix, createdAt: at, createdBy: this.#ctx.user.name, lastUsedAt: null, expiresAt: null, origin: 'issued' }]
		};
		this.#serviceAccounts.push(account);
		this.#audit('service_account.created', { locationId: null, subject: name }, `Added service account ${name} as ${request.role}`, null, issued.prefix);
		return this.#ctx.reply({ token: structuredClone(account), secret: issued.secret });
	}

	async rotateServiceAccountKey(name: string, rotation: KeyRotation): Promise<IssuedToken<ServiceAccount>> {
		this.#require('user.manage');
		const account = this.#serviceAccount(name);
		const [current] = account.keys;
		const issued = newServiceKey();
		const at = new Date();
		const kept: ServiceAccountKey[] = current && rotation.overlapMinutes ? [{ ...current, expiresAt: new Date(at.getTime() + rotation.overlapMinutes * 60_000).toISOString() }] : [];
		account.keys = [{ id: `sak-${randomHex(6)}`, prefix: issued.prefix, createdAt: at.toISOString(), createdBy: this.#ctx.user.name, lastUsedAt: null, expiresAt: null, origin: 'issued' }, ...kept];
		const overlap = rotation.overlapMinutes ? `; ${current?.prefix}… works for ${rotation.overlapMinutes} more minutes` : '; the old key stopped at once';
		this.#audit('service_account.key_rotated', { locationId: null, subject: name }, `Rotated ${name}'s key${overlap}`, current?.prefix ?? null, issued.prefix);
		return this.#ctx.reply({ token: structuredClone(account), secret: issued.secret });
	}

	async revokeServiceAccountKey(name: string, keyId: string): Promise<ServiceAccount> {
		this.#require('user.manage');
		const account = this.#serviceAccount(name);
		const key = account.keys.find((k) => k.id === keyId);
		if (!key) throw new ApiError(`${name} has no working key ${keyId}`, 404);
		account.keys = account.keys.filter((k) => k.id !== keyId);
		this.#audit('service_account.key_revoked', { locationId: null, subject: name }, `Stopped ${name}'s key ${key.prefix}…`, key.prefix, null);
		return this.#ctx.reply(structuredClone(account));
	}

	async setServiceAccountDisabled(name: string, disabled: boolean): Promise<ServiceAccount> {
		this.#require('user.manage');
		const account = this.#serviceAccount(name);
		if (account.disabled === disabled) throw new ApiError(`${name} is already ${disabled ? 'disabled' : 'enabled'}`, 409);
		account.disabled = disabled;
		this.#audit(disabled ? 'service_account.disabled' : 'service_account.enabled', { locationId: null, subject: name }, `${disabled ? 'Disabled' : 'Enabled'} service account ${name}`, disabled ? 'active' : 'disabled', disabled ? 'disabled' : 'active');
		return this.#ctx.reply(structuredClone(account));
	}

	async setServiceAccountRole(name: string, role: BuiltInRole): Promise<ServiceAccount> {
		this.#require('role.assign');
		const account = this.#serviceAccount(name);
		const before = account.role;
		account.role = role;
		this.#audit('service_account.role_changed', { locationId: null, subject: name }, `Gave ${name} ${role} everywhere`, before, role);
		return this.#ctx.reply(structuredClone(account));
	}

	#serviceAccount(name: string): ServiceAccount {
		const account = this.#serviceAccounts.find((a) => a.name === name);
		if (!account) throw new ApiError(`Unknown service account ${name}`, 404);
		return account;
	}

	// ---- audit and access ----

	async listAuditEntries(query: AuditQuery = {}): Promise<AuditEntry[]> {
		this.#require('audit.view');
		let entries = [...this.#data.auditEntries].sort((a, b) => b.at.localeCompare(a.at));
		if (query.actor) entries = entries.filter((e) => e.actor.name === query.actor);
		if (query.action) entries = entries.filter((e) => e.action === query.action);
		if (query.outcome) entries = entries.filter((e) => e.outcome === query.outcome);
		if (query.evidenceOnly) entries = entries.filter((e) => e.evidenceRead);
		if (query.limit) entries = entries.slice(0, query.limit);
		return this.#ctx.reply(structuredClone(entries));
	}

	async explainAccess(query: AccessQuery): Promise<AccessExplanation> {
		this.#requireOther(query.principal);
		if (!this.#data.accounts.some((a) => a.name === query.principal)) throw new ApiError(`Unknown account ${query.principal}`, 404);
		return this.#ctx.reply(explain(this.#access(), query));
	}

	async lookupDecision(decisionId: string): Promise<AccessDecision> {
		const id = decisionId.trim();
		const entry = this.#data.auditEntries.find((e) => e.decisionId === id);
		if (!entry) throw new ApiError(`No denied request has decision ID ${id}. Check it was copied in full, e.g. dec-4k7q2m.`, 404);
		if (entry.actor.name !== this.#ctx.user.name && !this.#can('audit.view')) throw new ApiError('That decision belongs to someone else; looking it up requires audit.view', 403);
		const action: Capability = (CAPABILITIES as readonly string[]).includes(entry.action) ? (entry.action as Capability) : 'role.assign';
		return this.#ctx.reply({
			decisionId: id,
			at: entry.at,
			query: { principal: entry.actor.name, action, locationId: entry.scope.locationId ?? this.#ctx.locations[0].id, subject: entry.scope.subject },
			summary: entry.summary
		});
	}

	async effectiveAccess(principal: string): Promise<EffectiveAccess> {
		this.#requireOther(principal);
		if (!this.#data.accounts.some((a) => a.name === principal)) throw new ApiError(`Unknown account ${principal}`, 404);
		return this.#ctx.reply(effective(this.#access(), principal));
	}

	async listAccessOverview(): Promise<AccessOverview[]> {
		if (!this.#can('user.manage') && !this.#can('role.assign')) throw new ApiError('Missing permission: user.manage', 403);
		const data = this.#access();
		const overview = this.#data.accounts.map((a) => {
			const cells = effective(data, a.name).cells;
			const risky = [...new Set(cells.filter((c) => c.coverage !== 'none').map((c) => c.action))].filter((c) => RISKY.includes(c));
			return { principal: a.name, riskyActions: risky };
		});
		return this.#ctx.reply(overview);
	}

	// ---- settings ----

	async serverSettings(): Promise<ServerSettings> {
		return this.#ctx.reply({
			serverVersion: this.#ctx.serverVersion,
			storage: 'postgresql',
			installedAt: new Date(this.#ctx.now - 120 * DAY).toISOString(),
			schemaChecksum: '6f1c2a9e4b7d0c3f8a5e2b1d9c4f7a0e3b6d8c1f5a2e9b4d7c0f3a6e1b8d5c2f',
			schemaAppliedAt: new Date(this.#ctx.now - 5 * DAY).toISOString(),
			storeBytes: 1_288_490_189,
			authMode: this.#ctx.authMode,
			schedulerEnabled: true,
			retention: [
				{ name: 'Run history', value: '90 days', description: 'Runs, schedule history and their events.' },
				{ name: 'Run logs', value: '14 days', description: 'What finished runs logged. The runs themselves are kept.' },
				{ name: 'Logged runs', value: '200', description: 'Newest finished runs per location target that keep their logs.' },
				{ name: 'Platform events', value: '30 days', description: 'Problems such as late schedules. Where each sensor is up to is always kept.' },
				{ name: 'Security audit log', value: '400 days', description: 'Can’t be changed or deleted early. Forward events to keep them longer.' },
				{ name: 'Warehouse statistics', value: '90 days', description: 'Row counts and table sizes, sampled over time.' },
				{ name: 'Activity telemetry', value: '14 days', description: 'Page views, kept apart from the audit log.' }
			]
		});
	}

	// ---- helpers ----

	#locationDetail(location: Location): LocationDetail {
		const extras = this.#data.locationExtras[location.id];
		const conn = this.#warehouse({ locationId: location.id }).find((c) => c.name === extras.warehouseConnection);
		return structuredClone({
			id: location.id,
			name: location.name,
			health: location.health ?? 'healthy',
			...extras,
			target: location.target,
			snapshot: location.snapshot ?? null,
			connectionTest: this.#connectionTests.get(`${location.id}/${extras.warehouseConnection}`) ?? extras.connectionTest,
			warehouses: conn ? mockConnectionDetails(conn).warehouses : []
		});
	}

	#warehouse(scope: Scope): MockWarehouse[] {
		return this.#data.warehouseByLocation[scope.locationId] ?? [];
	}

	#locationName(locationId: string): string {
		return this.#ctx.locations.find((l) => l.id === locationId)?.name ?? locationId;
	}

	#access(): AccessData {
		const { roles, assignments, accounts } = this.#data;
		return { roles, assignments, accounts, locations: this.#ctx.locations };
	}

	#withCounts(role: RoleDefinition): RoleDefinition {
		const holders = new Set(this.#data.assignments.filter((a) => a.role === role.name && !a.stale).map((a) => a.principal.name)).size;
		return { ...role, holders, recentlyMatched: recentlyMatchedCount(role) };
	}

	/** Explaining another account needs role.assign or audit.view. */
	#requireOther(principal: string) {
		if (principal !== this.#ctx.user.name && !this.#can('role.assign') && !this.#can('audit.view')) {
			throw new ApiError('Checking someone else’s access requires role.assign or audit.view', 403);
		}
	}

	#issueLocationToken(locationId: string): IssuedToken<LocationToken> {
		const secret = `sqbl_${randomHex(40)}`;
		const token: LocationToken = {
			id: `ltok-${randomHex(6)}`,
			locationId,
			prefix: secret.slice(0, 9),
			createdAt: new Date().toISOString(),
			createdBy: this.#ctx.user,
			lastUsedAt: null,
			revokedAt: null,
			state: 'active'
		};
		this.#data.locationTokens.unshift(token);
		return { token: structuredClone(token), secret };
	}

	#audit(
		action: AuditEntry['action'],
		scope: AuditEntry['scope'],
		summary: string,
		before: string | null = null,
		after: string | null = null,
		outcome: AuditEntry['outcome'] = 'allowed'
	) {
		this.#data.auditEntries.push({
			id: `aud-${randomHex(8)}`,
			at: new Date().toISOString(),
			actor: this.#ctx.user,
			action,
			outcome,
			scope,
			grantingRole: outcome === 'allowed' ? this.#ctx.role : null,
			decisionId: outcome === 'denied' ? `dec-${randomHex(6)}` : null,
			evidenceRead: false,
			summary,
			before,
			after,
			ip: '127.0.0.1',
			requestId: `req-${randomHex(12)}`
		});
	}

	#can(capability: Capability): boolean {
		return ROLE_CAPABILITIES[this.#ctx.role].includes(capability);
	}

	#require(capability: Capability) {
		if (!this.#can(capability)) throw new ApiError(`Missing permission: ${capability}`, 403);
	}
}

const RISKY: readonly Capability[] = ['run.rewrite_history', 'run.adhoc', ...ADMIN_ONLY];

