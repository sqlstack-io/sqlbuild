import type { Principal } from './principal';

export type AssignmentScope = { locationId: string | null };
export type AuditOutcome = 'allowed' | 'denied';
export type AuditEntry = {
	id: string;
	at: string;
	actor: Principal;
	/** A capability, or a recorded event such as `token.issued`; a denial carries the refused capability. */
	action: string;
	outcome: AuditOutcome;
	scope: AssignmentScope & { subject: string | null };
	/** Role that granted the action, or for denials null. */
	grantingRole: string | null;
	/** Denials: the decision ID returned in the permission error, for the access checker. */
	decisionId: string | null;
	evidenceRead: boolean;
	summary: string;
	before: string | null;
	after: string | null;
	ip: string;
	requestId: string;
};

export type AuditQuery = {
	actor?: string;
	action?: string;
	outcome?: AuditOutcome;
	evidenceOnly?: boolean;
	limit?: number;
};
