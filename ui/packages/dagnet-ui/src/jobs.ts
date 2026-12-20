import type { RunRef } from './run-status';

/** What a schedule tick or sensor request does while a run of the job is active; people's runs always queue. */
export type OverlapPolicy = 'queue' | 'skip';
/** A job's `[retry]`: a failed run reruns from failure up to `retries` times (`attempts` is one more, counting the first run), `retryDelaySeconds` (`delay_seconds`) after the last ended. */
export type OnFailure = { retries: number; retryDelaySeconds: number };
export type JobKind = 'job' | 'job_group';

export type JobRow = {
	key: string;
	kind: JobKind;
	description: string;
	/** Selector for jobs; null for groups. */
	select: string | null;
	nodeCount: number;
	/** Null where the server doesn't report it (also `onFailure`, `sourceFile`). */
	overlap: OverlapPolicy | null;
	onFailure: OnFailure | null;
	owner: string | null;
	sourceFile: string | null;
	triggerIds: string[];
	lastRun: RunRef | null;
};

export const overlapHelp: Record<OverlapPolicy, string> = {
	queue: 'A schedule tick or sensor request while a run of this job is active queues another run after it',
	skip: 'A schedule tick or sensor request while a run of this job is active is skipped and recorded on the tick or check'
};

/** Short plain wording of an overlap policy; the policy name goes in a tooltip. */
export const overlapPlain: Record<OverlapPolicy, string> = {
	queue: 'Queue',
	skip: 'Skip'
};

/** A whole delay in its largest exact unit, e.g. 300 → `5 min`, 5400 → `90 min`, 7200 → `2 h`. */
function delayText(seconds: number): string {
	if (seconds && seconds % 3600 === 0) return `${seconds / 3600} h`;
	if (seconds && seconds % 60 === 0) return `${seconds / 60} min`;
	return `${seconds} s`;
}

/** A `[retry]` policy as a fact beside the "Retries" key, e.g. "2 × 5 min", "1 × 15 min" or "3 × immediate". */
export function onFailureText(policy: OnFailure): string {
	return `${policy.retries} × ${policy.retryDelaySeconds ? delayText(policy.retryDelaySeconds) : 'immediate'}`;
}

/** A job's overlap and retries for a list cell; empty when it uses the defaults. */
export function jobPolicyText(job: { overlap: OverlapPolicy | null; onFailure: OnFailure | null }): string {
	return [job.overlap === 'skip' ? 'Skip if running' : null, job.onFailure ? `Retry ${onFailureText(job.onFailure)}` : null].filter(Boolean).join(' · ');
}

// Pure helpers for the Jobs list.

/** One selection token split for display: a dimmed `tag:`-style prefix and the name that stands out. */
export interface SelectionToken {
	/** The whole token, e.g. `+tag:orders`. */
	token: string;
	/** Graph operators and the method, e.g. `+tag:`; empty for a bare model name or path. */
	prefix: string;
	name: string;
}

/** Splits a job's selection into one token per selector, at spaces and commas, with its method prefix. */
export function selectionTokens(select: string | null | undefined): SelectionToken[] {
	return (select ?? '')
		.trim()
		.split(/[\s,]+/)
		.filter(Boolean)
		.map((token) => {
			const m = /^([@+\d]*[a-z][a-z0-9_]*:)(.+)$/i.exec(token);
			return m ? { token, prefix: m[1], name: m[2] } : { token, prefix: '', name: token };
		});
}

/**
 * A job owner: a person (an email) with initials in a coloured circle and a readable name, or a team
 * (anything else, such as `team:orders`) shown as a label without initials.
 */
export interface OwnerChip {
	kind: 'person' | 'team';
	/** Null for a team. */
	initials: string | null;
	name: string;
	colour: string;
	/** The owner as declared, e.g. the full email, for the hover text. */
	full: string;
}

/** Light enough for dark initials on either theme. */
const OWNER_COLOURS = ['#7cc4fa', '#a78bfa', '#3ecf8e', '#f5b13d', '#f0a3c4', '#8bd3c7'];

/**
 * The chip for an owner: a person for an email (`jane.doe@example.com` → `JD`, `Jane Doe`), a team for
 * anything else (`team:orders` → `orders`), or null when there's none.
 */
export function ownerChip(owner: string | null | undefined): OwnerChip | null {
	const full = owner?.trim() ?? '';
	if (!full) return null;
	if (!full.includes('@')) {
		// A `kind:` prefix such as `team:` or `group:` says what it is; the label is the rest.
		const name = full.replace(/^[a-z]+:/i, '') || full;
		return { kind: 'team', initials: null, name, colour: '', full };
	}
	const local = full.slice(0, full.indexOf('@')) || full;
	const words = local.split(/[\s._-]+/).filter(Boolean);
	const name = words.map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(' ') || local;
	const letters = words.length > 1 ? words[0].charAt(0) + words[1].charAt(0) : (words[0] ?? local).slice(0, 2);
	let hash = 0;
	for (const ch of local.toLowerCase()) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
	return { kind: 'person', initials: letters.toUpperCase(), name, colour: OWNER_COLOURS[hash % OWNER_COLOURS.length], full };
}
