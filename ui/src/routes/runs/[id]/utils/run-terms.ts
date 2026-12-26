// SQLBuild's run terms (@sqlstack/dagnet-ui/run-tree/run-terms.ts): folders by the Catalog's grouping.

import type { CatalogNode, RunNode } from '$lib/api';
import { folderOf } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
import { runTerms as termsOf, type RunTerm } from '@sqlstack/dagnet-ui/run-tree/run-terms';
import type { TreeRow } from './run-tree';

export { TERM_GROUPS, suggestTerms, type RunTerm, type TermGroup, type TermKind } from '@sqlstack/dagnet-ui/run-tree/run-terms';

/** The run's terms, each counted over its nodes. */
export const runTerms = (nodes: readonly RunNode[], counted: readonly RunNode[], jobs: readonly TreeRow[], catalogOf: (nodeKey: string) => CatalogNode | undefined, runId: string, live: boolean): RunTerm[] => termsOf(nodes, counted, jobs, catalogOf, runId, live, folderOf);
