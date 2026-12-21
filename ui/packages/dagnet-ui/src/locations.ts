/** Health is absent for a partial viewer, even if the location itself is visible. */
export type LocationRow = {
	id: string;
	name: string;
	health: string | null;
	activeProblems: number;
	liveInstances: number;
	lastSeenAt: string | null;
	snapshot: { generation: number; publishedAt: string; gitRevision: string; gitAuthor: string } | null;
};
