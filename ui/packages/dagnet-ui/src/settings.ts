export type AuthMode = 'oidc' | 'trusted_proxy' | 'password' | 'disabled' | 'keys';
export type RetentionSetting = { name: string; value: string; description: string };

export type ServerSettings = {
	serverVersion: string;
	storage: 'postgresql' | 'sqlite';
	installedAt: string;
	/** A server starts only on the exact schema it creates, so a running server's schema is always current. */
	schemaChecksum: string;
	schemaAppliedAt: string;
	/** The control store's database size on disk. */
	storeBytes: number;
	authMode: AuthMode;
	/** Whether this server runs the scheduler; another server may hold the lease. */
	schedulerEnabled: boolean;
	retention: RetentionSetting[];
};
