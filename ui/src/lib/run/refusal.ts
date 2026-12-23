// `sqb`'s refusals, read by the shared reader.

import { refusalReader } from '@sqlstack/dagnet-ui/refusal';

export type { Refusal } from '@sqlstack/dagnet-ui/refusal';

export const refusalOf = refusalReader('sqb');
