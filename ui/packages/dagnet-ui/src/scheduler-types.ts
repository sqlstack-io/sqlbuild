export type SchedulerInstance = {
	/** The ID the server checks in and holds the scheduler lease under. */
	instanceId: string;
	/** Null for a server that doesn't report it. */
	version: string | null;
	/** False for servers started with `--no-scheduler`; null for a server that doesn't report it. */
	schedulerEnabled: boolean | null;
	lastSeenAt: string;
};

export type SchedulerLease = {
	holder: string;
	/** How many times a server has taken the lease. */
	epoch: number;
	expiresAt: string;
};

export type SchedulerStatus = {
	/** Null when no server holds the leader lease. */
	lease: SchedulerLease | null;
	/** Servers that checked in within the last few minutes, newest first. */
	instances: SchedulerInstance[];
};

export type PlatformHealth = {
	scheduler: SchedulerStatus;
};
