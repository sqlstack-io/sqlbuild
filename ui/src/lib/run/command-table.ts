// The ad-hoc verbs and flags, generated from the CLI's command table and ad-hoc
// allowlist by `npm run gen:command-table`. Never hand-edit the generated JSON.

import type { Capability, LaunchVerb } from '$lib/api';
import { commandGrammar, type FlagSpec as SharedFlagSpec, type VerbSpec as SharedVerbSpec } from '@sqlstack/dagnet-ui/command';
import table from './command-table.generated.json';

export type { FlagType, RefusedFlag } from '@sqlstack/dagnet-ui/command';
export type FlagSpec = SharedFlagSpec<Capability>;
export type VerbSpec = SharedVerbSpec<LaunchVerb, Capability>;

export const VERBS = table.verbs as VerbSpec[];

/** `sqb`'s commands, read by its table. */
export const grammar = commandGrammar('sqb', VERBS);

export const { verbSpec, flagSpec } = grammar;
