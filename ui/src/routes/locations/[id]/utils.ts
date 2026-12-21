// Pure helpers for the location detail page.

import type { MissingProviderSecrets } from '$lib/api/types/platform';

/** "a", "a and b", "a, b and c". */
const andList = (parts: string[]) => (parts.length < 2 ? parts.join('') : `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}`);

/** A snapshot node key's name: `raw_payments` for `source:raw_payments`. */
export const nodeName = (key: string) => key.slice(key.indexOf(':') + 1);

/** A provider's unset variables: "ORDERS_API_KEY", or "A and B". */
export const variablesOf = (p: MissingProviderSecrets) => andList(p.settings.map((s) => s.variable));

/** The one-line summary of the providers missing secrets the target doesn't allow: "orders_api needs ORDERS_API_KEY". */
export function secretsSummary(problems: MissingProviderSecrets[]): string {
	return problems.map((p) => `${p.provider} needs ${variablesOf(p)}`).join(' · ');
}

/** What an allowed provider's missing secrets mean: its nodes still can't run here. */
export function allowedSecretsNote(p: MissingProviderSecrets): string {
	const nodes = p.nodes.length ? `; runs of ${andList(p.nodes.map(nodeName))} stop before the warehouse` : '';
	return `${p.provider} is missing ${variablesOf(p)}, which this target allows (allow_missing_secrets)${nodes}`;
}
