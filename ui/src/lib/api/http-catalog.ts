import type { components } from "$control/schema.d.ts";
import { shortName, viewFields } from "$lib/build-area/labels";
import { cardStatus } from "@sqlstack/dagnet-ui/lineage/catalog-graph";
import { withBehind } from "./node-states";
import type {
  CatalogNode,
  CatalogNodeDetail,
  Check,
  CheckCounts,
  ColumnDef,
  ColumnLens,
  ColumnLineage,
  ListedAudit,
  MicrobatchCoverage,
  NodeCost,
  NodeJob,
  NodeOutcome,
  NodeRunEntry,
  NodeState,
  NodeStates,
  NodeStatusDelta,
  WarehouseObject,
} from "./types/build";
import type { NodeBuildCost, NodeKind } from "./types/operate";
import type { MaintenanceHistory } from "./types/platform";

type Wire = components["schemas"];

/** Snapshot kinds that are graph nodes under their own name; models take theirs from the materialization. */
const GRAPH_KINDS: ReadonlySet<string> = new Set<NodeKind>([
  "source",
  "seed",
  "asset",
  "loader",
  "udf",
  "table_fn",
]);

/**
 * Every graph node kind is a catalog node: models, sources, seeds, Python nodes and functions.
 * Audits, SQL tests, scenarios, checks, macros and hooks are not.
 */
export function kindOf(
  wire: Pick<Wire["CatalogNodeRecord"], "kind" | "materialization">,
): NodeKind | null {
  if (GRAPH_KINDS.has(wire.kind)) return wire.kind as NodeKind;
  if (wire.kind !== "model") return null;
  if (wire.materialization === "view") return "view";
  return wire.materialization?.startsWith("incremental")
    ? "incremental"
    : "table";
}

/**
 * One node of the current snapshot. The server reports declared metadata, the newest fingerprint,
 * the newest decisive outcome, whether the definition changed since that fingerprint, and its
 * checks by their newest results. It reports no groups, so pages group by folder instead. The
 * fingerprint's run is a `sqb` run, not a scheduler run. Staleness from upstream builds needs the
 * whole listing, so `toCatalogNodes` adds it.
 */
export function toCatalogNode(
  wire: Wire["CatalogNodeRecord"],
): CatalogNode | null {
  const kind = kindOf(wire);
  if (!kind) return null;
  const state = toNodeState(wire);
  return {
    key: wire.node_key,
    kind,
    materialization:
      kind === "source" ||
      kind === "seed" ||
      kind === "udf" ||
      kind === "table_fn"
        ? null
        : (wire.materialization ?? null),
    group: null,
    tags: wire.tags,
    description: wire.description ?? "",
    path: wire.path ?? "",
    ...viewFields({
      kind,
      materialization: wire.materialization ?? null,
      path: wire.path ?? "",
    }),
    upstream: wire.dependencies,
    relation: wire.relation
      ? {
          database: wire.relation.database ?? null,
          schema: wire.relation.schema,
          name: wire.relation.name,
        }
      : null,
    columnCount: wire.column_count ?? 0,
    lastBuild: state.lastBuild,
    lastOutcome: state.lastOutcome,
    stale:
      state.definitionChanged && state.lastBuild
        ? [
            {
              reason: "changed",
              change: "definition",
              detail: "The definition changed since it was last built here.",
              since: state.lastBuild.builtAt,
            },
          ]
        : [],
    sourceFreshness: state.sourceFreshness,
    checks: state.checks,
    // The listing carries no state; the node-states read sets it.
    status: null,
    statusAt: null,
  };
}

/**
 * A node's build state, from its listing record or the node-states map, which carry the same fields. The last build's
 * scheduler run and job are the newest attempt's when that attempt succeeded at or after the build; a build outside the
 * scheduler, or one older than a later attempt, names none.
 */
export function toNodeState(wire: Wire["NodeState"]): NodeState {
  const outcome = wire.last_outcome?.status;
  const build = wire.last_build;
  const attempt = wire.last_outcome;
  const byAttempt =
    !!build &&
    !!attempt?.run_id &&
    (outcome === "success" || outcome === "warn") &&
    Date.parse(attempt.at) >= Date.parse(build.observed_at);
  const freshness = "source_freshness" in wire ? wire.source_freshness : null;
  return {
    lastBuild: build
      ? {
          fingerprintRunId: build.run_id,
          runId: byAttempt ? (attempt?.run_id ?? null) : null,
          jobKey: byAttempt ? (attempt?.job_key ?? null) : null,
          builtAt: build.observed_at,
          fingerprint: build.version_hash,
        }
      : null,
    lastOutcome:
      outcome === "success" || outcome === "warn" || outcome === "failed"
        ? outcome
        : null,
    definitionChanged: wire.definition_changed,
    // A recording from an older server, such as the static demo's, has no counts: unknown, not zero.
    checks: wire.checks ?? null,
    status: "status" in wire ? (wire.status ?? null) : null,
    statusAt: "status_at" in wire ? (wire.status_at ?? null) : null,
    sourceFreshness: freshness
      ? {
          status: freshness.status ?? null,
          loadedAt: freshness.loaded_at ?? null,
          checkedAt: freshness.checked_at,
          warnAfterSeconds: freshness.warn_after_seconds ?? null,
          errorAfterSeconds: freshness.error_after_seconds ?? null,
        }
      : null,
  };
}

export function toNodeStates(wire: Wire["NodeStatesRecord"]): NodeStates {
  const build = wire.changed_build;
  return {
    snapshotId: wire.snapshot_id ?? null,
    version: wire.version,
    states: Object.fromEntries(
      Object.entries(wire.states).map(([key, state]) => [
        key,
        toNodeState(state),
      ]),
    ),
    changedBuild: build
      ? {
          generation: build.generation,
          neverBuilt: build.never_built ?? [],
          loads: build.loads ?? [],
          pythonAssets: build.python_assets ?? [],
          changed: build.changed,
          downstream: build.downstream,
          failing: build.failing ?? null,
        }
      : null,
  };
}

/**
 * The changed states a `node_status` notice carries, or null for a notice without them, as an
 * older server sends. Malformed states are dropped rather than applied.
 */
export function toNodeStatusDelta(data: unknown): NodeStatusDelta | null {
  if (!data || typeof data !== "object") return null;
  const {
    version,
    previous_version: previousVersion,
    states,
    full,
  } = data as {
    version?: unknown;
    previous_version?: unknown;
    states?: unknown;
    full?: unknown;
  };
  if (typeof version !== "number" || typeof previousVersion !== "number")
    return null;
  if (full === true) return { version, previousVersion, full: true };
  if (!states || typeof states !== "object") return null;
  return {
    version,
    previousVersion,
    states: Object.fromEntries(
      Object.entries(states as Record<string, Wire["NodeState"]>).map(
        ([key, state]) => [key, toNodeState(state)],
      ),
    ),
  };
}

/** Catalog nodes in listing order, keeping only dependencies that are themselves listed. */
export function toCatalogNodes(
  wire: Wire["CatalogNodeRecord"][],
): CatalogNode[] {
  const nodes = wire.flatMap((node) => toCatalogNode(node) ?? []);
  const keys = new Set(nodes.map((node) => node.key));
  const audits = new Map<string, ListedAudit[]>();
  for (const audit of wire) {
    if (audit.kind !== "audit") continue;
    const target =
      audit.target === undefined ? targetFromKey(audit.node_key) : audit.target;
    const listed: ListedAudit = {
      key: audit.node_key,
      name: audit.name,
      column: target?.column ?? null,
    };
    // The one its target names, though it may read others, as a relationships audit reads the model it points at.
    // A cross-model audit has no target, so it belongs to each node it reads.
    for (const owner of new Set(
      target ? [`${target.kind}:${target.name}`] : audit.dependencies,
    ))
      audits.set(owner, [...(audits.get(owner) ?? []), listed]);
  }
  const linked = nodes.map((node) => ({
    ...node,
    upstream: node.upstream.filter((key) => keys.has(key)),
    audits: audits.get(node.key) ?? [],
  }));
  return withBehind(linked);
}

/**
 * An audit's target read from its key, `audit:<name>:<kind>:<node>[:<column>]`, for servers that list no `target`
 * (the field is absent, where a newer server sends null for an audit without one). The kind is the first part after
 * the name that names a node kind, so a name or column holding `:` stays whole.
 */
function targetFromKey(key: string): Wire["CatalogAuditTarget"] | null {
  const parts = key.split(":");
  const at = parts.findIndex(
    (part, i) => i >= 2 && i + 1 < parts.length && AUDITED_KINDS.has(part),
  );
  return at < 0
    ? null
    : {
        kind: parts[at],
        name: parts[at + 1],
        column: parts.slice(at + 2).join(":") || null,
      };
}

const AUDITED_KINDS = new Set(["model", "seed", "source"]);

/**
 * A check's audit key, as the node listing names the audit. A singular audit declares no target, so the listing keys
 * it `audit:<name>`, though its result names the model or source it was attached to when it reads one.
 */
function auditKeyOf(check: Check, listed: ReadonlySet<string>): string {
  const bare = `audit:${check.name}`;
  if (!check.node) return bare;
  const full = [
    "audit",
    check.name,
    check.attachment,
    check.node,
    ...(check.column ? [check.column] : []),
  ].join(":");
  // A generic audit may share a singular audit's name, so its own key wins where the listing has it.
  return !listed.has(full) && listed.has(bare) ? bare : full;
}

/** Passing, warning and failing by each check's newest result; checks without one count only towards the total. */
export function checkCountsOf(checks: Check[]): CheckCounts {
  const outcome = (c: Check) => c.latest?.outcome;
  return {
    total: checks.length,
    passing: checks.filter((c) => outcome(c) === "pass").length,
    warning: checks.filter((c) => outcome(c) === "warn").length,
    failing: checks.filter((c) => ["fail", "error"].includes(outcome(c) ?? ""))
      .length,
  };
}

/** The listed node a key or bare name refers to, preferring a model; migrations name models without their kind. */
export function findNode(
  nodes: CatalogNode[],
  ref: string,
): CatalogNode | null {
  return (
    nodes.find((n) => n.key === ref) ??
    nodes.find((n) => n.key === `model:${ref}`) ??
    nodes.find((n) => shortName(n.key) === ref) ??
    null
  );
}

/** Jobs and groups whose resolved selection includes the node, with the triggers that start each. */
export function nodeJobsOf(
  nodeKey: string,
  jobs: Wire["JobRecord"][],
  triggers: Wire["TriggerRecord"][],
): NodeJob[] {
  return jobs
    .filter((job) => job.selection.includes(nodeKey))
    .map((job) => ({
      key: job.job_key,
      kind: job.kind === "job_group" ? "job_group" : "job",
      triggerIds: triggers
        .filter((t) => t.job_key === job.job_key)
        .map((t) => t.trigger_id),
    }));
}

const FINISHED: readonly NodeOutcome[] = [
  "success",
  "warn",
  "failed",
  "skipped",
];

/** Finished builds of the node by scheduler runs, newest first; queued, running and cancelled attempts are left out. */
export function toNodeRuns(wire: Wire["NodeRunRecord"][]): NodeRunEntry[] {
  return wire.flatMap((r) => {
    const outcome = FINISHED.find((o) => o === r.status);
    if (!outcome) return [];
    const started = r.started_at ?? r.queued_at;
    return [
      {
        runId: r.run_id,
        fingerprintRunId: null,
        jobKey: r.job_key ?? null,
        outcome,
        startedAt: started,
        durationMs:
          r.started_at && r.ended_at
            ? Date.parse(r.ended_at) - Date.parse(r.started_at)
            : null,
        rows: r.rows_affected ?? r.table_rows ?? null,
        message: r.skipped_because_of
          ? `Skipped because ${shortName(r.skipped_because_of)} did not succeed`
          : (r.error_code ?? null),
      },
    ];
  });
}

/** The node's relation as last synced, with its sampled row counts; null until a sync has observed the relation. */
export function warehouseOf(
  node: CatalogNode,
  status: Wire["NodeStatus"] | null,
  statistics: Wire["WarehouseStatisticsRecord"][],
): WarehouseObject | null {
  if (!node.relation || status?.physical.status !== "observed") return null;
  const { observed_at, record } = status.physical.observation;
  const stats = statistics.flatMap((r) =>
    r.row_count === null || r.row_count === undefined
      ? []
      : [{ at: r.observed_at, rows: r.row_count, bytes: r.byte_count ?? null }],
  );
  const newest = statistics.at(-1);
  return {
    relation: node.relation,
    objectType: record.relation_type
      .toLowerCase()
      .replace(/^base table$/, "table"),
    rows: newest?.row_count ?? null,
    bytes: newest?.byte_count ?? null,
    columns: (record.columns ?? []).map((c) => ({
      name: c.name,
      actualType: c.data_type,
    })),
    stats,
    syncedAt: observed_at,
  };
}

/** Recorded coverage of a concurrent microbatch model, with its holes counted. */
export function toMicrobatchCoverage(
  wire: Wire["MicrobatchCoverage"],
): MicrobatchCoverage {
  return {
    cursorColumn: wire.cursor_column,
    cursorType: wire.cursor_type,
    batchSize: wire.batch_size,
    earliest: wire.earliest,
    contiguousFrontier: wire.contiguous_frontier ?? null,
    knownGaps: wire.known_gaps.length,
    batches: wire.batches.map((b) => ({
      start: b.start,
      end: b.end,
      state: b.state,
      runId: b.run_id ?? null,
    })),
    batchesTruncated: wire.batches_truncated,
  };
}

/**
 * The synced relation's columns, or before a sync has observed it the ones the snapshot declares, each with its declared
 * description and the audits attached to it. Warehouses may fold a declared name's case, so names match ignoring it.
 */
function columnsOf(
  physical: { name: string; data_type?: string | null }[] | null,
  declared: Wire["DeclaredColumn"][],
  audits: ListedAudit[],
): ColumnDef[] {
  const same = (a: string | null, b: string) =>
    a?.toLowerCase() === b.toLowerCase();
  const listed = physical ?? declared;
  return listed.map((c) => ({
    name: c.name,
    type: c.data_type ?? null,
    description: declared.find((d) => same(d.name, c.name))?.description ?? "",
    audits: audits.filter((a) => same(a.column, c.name)).map((a) => a.name),
  }));
}

/**
 * A listed node with its status, SQL or Python source, run history, jobs, checks, build costs, synced warehouse
 * object, and the renames and moves into it (`moves`). `sql` and `code` are null when the person may not see
 * source; `runs`, `jobs` and `history` are null when their reads failed.
 */
export function nodeDetailOf(
  nodes: CatalogNode[],
  node: CatalogNode,
  status: Wire["NodeStatus"] | null,
  sql: Wire["NodeSql"] | null,
  checks: Check[] | null,
  {
    runs = null,
    jobs = null,
    statistics = [],
    microbatch = null,
    costs = null,
    now = Date.now(),
    moves = null,
  }: {
    runs?: NodeRunEntry[] | null;
    jobs?: NodeJob[] | null;
    statistics?: Wire["WarehouseStatisticsRecord"][];
    microbatch?: MicrobatchCoverage | null;
    costs?: NodeBuildCost[] | null;
    now?: number;
    moves?: MaintenanceHistory | null;
  } = {},
): CatalogNodeDetail {
  // Checks name their node without its kind, so the attachment tells a source from a model of the same name. A
  // singular audit's result may name no node, or only one of those it reads, so the listing's audits match it by key.
  // Unread checks (null) leave every audit's state unknown, so none is called unchecked.
  const audits = node.audits ?? [];
  const listed = new Set(audits.map((a) => a.key));
  const every = new Set(
    nodes.flatMap((n) => (n.audits ?? []).map((a) => a.key)),
  );
  const keyOf = (c: Check) => auditKeyOf(c, every);
  const own = (checks ?? []).filter(
    (c) =>
      c.node === node.key ||
      `${c.attachment}:${c.node}` === node.key ||
      listed.has(keyOf(c)),
  );
  const evaluated = new Set(own.map(keyOf));
  const physical =
    status?.physical.status === "observed"
      ? status.physical.observation.record
      : null;
  return {
    ...node,
    // A model's own description comes with its status, kept out of its definition so it changes no hash.
    description: node.description || status?.description || "",
    stale: node.stale ?? [],
    checks: checkCountsOf(own),
    downstream: nodes
      .filter((n) => n.upstream.includes(node.key))
      .map((n) => n.key),
    recentOutcomes: (runs ?? [])
      .slice(0, 40)
      .map((r) => r.outcome)
      .reverse(),
    lastRows: statistics.at(-1)?.row_count ?? null,
    rowsDelta: rowsDeltaOf(statistics),
    lastDurationMs:
      runs?.find((r) => r.durationMs !== null)?.durationMs ?? null,
    cost: nodeCostOf(costs ?? [], now),
    columns: columnsOf(
      physical?.columns ?? null,
      status?.declared_columns ?? [],
      audits,
    ),
    sql: sql?.raw_sql
      ? { raw: sql.raw_sql, compiled: sql.compiled_sql ?? sql.raw_sql }
      : null,
    code: sql?.python_source
      ? { file: sql.path ?? "", source: sql.python_source }
      : null,
    builds: [],
    jobs,
    runs,
    checkResults: own,
    uncheckedAudits:
      checks === null ? [] : audits.filter((a) => !evaluated.has(a.key)),
    warehouse: warehouseOf(node, status, statistics),
    microbatch,
    history: moves && {
      // A move found in the warehouse names only its old table; one between schemas keeps the model's table name, which an alias makes differ from the model's.
      formerNames: [
        ...new Set(
          moves.migrations.flatMap((m) => {
            const name = m.originModel ?? m.origin.name.toLowerCase();
            return name === m.destinationModel ||
              (!m.originModel && name === m.destination.name.toLowerCase())
              ? []
              : [name];
          }),
        ),
      ],
      migrations: moves.migrations,
      oldNameViews: moves.oldNameViews,
    },
  };
}

/** The newest costed build's credits, and the sum over builds started in the 24 hours before `now`; null before any build is costed. */
function nodeCostOf(costs: NodeBuildCost[], now: number): NodeCost | null {
  const costed = costs
    .filter((c) => c.status === "complete" || c.status === "partial")
    .sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt));
  if (!costed.length) return null;
  const last24h = costed
    .filter((c) => now - Date.parse(c.startedAt) <= 86_400_000)
    .reduce((sum, c) => sum + c.credits, 0);
  return { perBuild: costed[0].credits, last24h, unit: "credits" };
}

/** How the row count moved between the warehouse's two newest samples that counted rows; null until there are two, or when the newest counted none. */
function rowsDeltaOf(
  statistics: Wire["WarehouseStatisticsRecord"][],
): number | null {
  if (statistics.at(-1)?.row_count == null) return null;
  const counted = statistics.flatMap((s) =>
    s.row_count == null ? [] : [s.row_count],
  );
  return counted.length >= 2
    ? counted[counted.length - 1] - counted[counted.length - 2]
    : null;
}

/** A kept name through `direct` or `star` is a passthrough, a new name a rename; every other transform changes the value. */
function lensOf(edge: Wire["ColumnLineageEdge"]): ColumnLens {
  if (edge.transform !== "direct" && edge.transform !== "star")
    return "transform";
  return edge.source_column === edge.target_column ? "passthrough" : "rename";
}

/** The compiler's transform kind as a label, such as `Cast`; passthroughs and renames keep the lens's own name. */
function transformLabel(edge: Wire["ColumnLineageEdge"]): string | undefined {
  if (lensOf(edge) !== "transform") return undefined;
  return edge.transform === "unknown"
    ? "Transformed"
    : edge.transform.charAt(0).toUpperCase() + edge.transform.slice(1);
}

/**
 * Column lineage around one node, named and coloured from the catalog listing, with the compiled SQL
 * of each model whose SQL was read (`sqls`) and each column's defining expression in it; null before
 * a snapshot publishes lineage for the node.
 */
export function toColumnLineage(
  read: Wire["ColumnLineageRead"],
  nodes: CatalogNode[],
  sqls: Wire["NodeSql"][] = [],
): ColumnLineage | null {
  if (!read.edges.length) return null;
  const listed = new Map(nodes.map((n) => [n.key, n]));
  return {
    models: read.nodes.flatMap((n) => {
      const node = listed.get(n.node_key);
      const columns = n.columns.map((c) => ({
        name: c.name,
        type: c.data_type ?? "",
      }));
      return node
        ? [
            {
              id: n.node_key,
              name: shortName(n.node_key),
              kind: node.kind,
              status: cardStatus(node),
              columns,
            },
          ]
        : [];
    }),
    edges: read.edges.map((e) => [
      `${e.source_key}.${e.source_column}`,
      `${e.target_key}.${e.target_column}`,
      lensOf(e),
      transformLabel(e),
    ]),
    sql: Object.fromEntries(
      sqls.flatMap((q) =>
        q.compiled_sql ? [[q.node_key, q.compiled_sql]] : [],
      ),
    ),
    expressions: Object.fromEntries(
      sqls.flatMap((q) =>
        q.compiled_sql
          ? [
              [
                q.node_key,
                expressionsOf(q.compiled_sql, q.expression_ranges ?? {}),
              ],
            ]
          : [],
      ),
    ),
  };
}

/** Each column's defining expression, cut from the compiled SQL by the server's `[start, end)` UTF-8 byte ranges. */
function expressionsOf(
  sql: string,
  ranges: Record<string, number[]>,
): Record<string, { text: string; at: number }> {
  const bytes = new TextEncoder().encode(sql);
  const text = new TextDecoder();
  // The ranges count UTF-8 bytes; the UI slices the SQL by character, so the start is counted again in characters.
  return Object.fromEntries(
    Object.entries(ranges).flatMap(([column, [start, end]]) =>
      end > start && end <= bytes.length
        ? [
            [
              column,
              {
                text: text.decode(bytes.subarray(start, end)),
                at: text.decode(bytes.subarray(0, start)).length,
              },
            ],
          ]
        : [],
    ),
  );
}
