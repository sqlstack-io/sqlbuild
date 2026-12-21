// `sqb`'s refusals, read by the shared reader.

import { refusalReader } from '$lib/shared/refusal';

export type { Refusal } from '$lib/shared/refusal';

export const refusalOf = refusalReader('sqb');
