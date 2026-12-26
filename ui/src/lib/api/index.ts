import type { ApiClient } from "./client";
import { createHttpClient } from "./http-client";
import { MockApiClient, type MockOptions } from "./mock/mock-client";
import { largeProject } from "./mock/large-project";
import { deepGroup } from "./mock/deep-group";
import { costProject } from "./mock/cost-project";
import { hugeProject } from "./mock/huge-project";
import { cloneProject } from "./mock/clone-plan";
import { tangledProject } from "./mock/tangled-project";
import { loopsProject } from "./mock/loops-project";
import { awkward } from "./mock/awkward";
import { missingSecrets } from "./mock/missing-secrets";
import { calm } from "./mock/calm";
import { lostRun } from "./mock/lost-run";
import { stoppedRun } from "./mock/stopped-run";
import { SYNC_SCENARIOS, syncScenario, type SyncScenario } from "./mock/sync-scenarios";
import { replayFetch, type Recording } from "./replay";
export { READ_ONLY_MESSAGE } from "./replay";
import { LocalChangeBus } from "./signals";
import { to } from "$lib/paths";
import type { BuiltInRole } from "./types";

export type { ApiClient } from "./client";
export type { SyncScenario } from "./mock/sync-scenarios";
export { ApiError, isRefusal, isUnsupported, SensorChoiceNeeded } from "./client";
export * from "./types";
export * from "./signals";
export { mergePlanPage } from "./http-runs";
export { hasCapability, hasAnyCapability } from "@sqlstack/dagnet-ui/shell/capabilities";
export { ADMIN_CAPABILITIES } from "./capabilities";

const ROLES: readonly BuiltInRole[] = [
  "viewer",
  "operator",
  "developer",
  "admin",
];
const EVENTS: readonly NonNullable<MockOptions["events"]>[] = [
  "default",
  "none",
  "all",
];
const LIVE: readonly NonNullable<MockOptions["connection"]>[] = [
  "live",
  "reconnecting",
  "offline",
];

/** The static demo (`VITE_SQB_DEMO=1`): the server client replaying a recording served beside the app. */
export const DEMO = import.meta.env.VITE_SQB_DEMO === "1";

/** What the demo offers none of: writes no capability gates, and reads its recording holds no answer to. */
const DEMO_OFF: ReadonlySet<keyof ApiClient> = new Set([
  "acknowledgeRun",
  "acknowledgeCondition",
  "confirmStopped",
  "dismissSkippedEvents",
  "cancelMatchingRuns",
  "createPasswordAccount",
  "evaluateSelection",
  "getStatementSql",
  "getNodeOutputIndex",
  "getRunNodeErrors",
  "getCheckEvidence",
  "getRunCheckEvidence",
  "getCheckSql",
  "listRunWarehouses",
]);

let recording: Promise<Recording> | null = null;
/** The checks whose page the demo's recording holds, by id; known once it has loaded, before any page reads. */
let recordedChecks: ReadonlySet<string> = new Set();
const RECORDED_CHECK = /\/targets\/[^/]+\/checks\/([^/?]+)$/;

/** The demo's recording, fetched once. */
function loadRecording(): Promise<Recording> {
  recording ??= fetchRecording().then((r) => {
    recordedChecks = new Set(
      r.responses.flatMap((x) => {
        const id = x.method === "GET" ? RECORDED_CHECK.exec(x.url)?.[1] : undefined;
        return id ? [decodeURIComponent(id)] : [];
      }),
    );
    return r;
  });
  return recording;
}

/** Whether a check's page opens: outside the demo always; in it only for a check its recording holds. */
export function opensCheck(id: string): boolean {
  return !DEMO || recordedChecks.has(id);
}

/** The commands the demo's recording planned, as the plan request sends them, such as `["build", "--select", "job:marts_job"]`. */
export async function demoPlanCommands(): Promise<string[][]> {
  const { responses } = await loadRecording();
  const commands = responses
    .filter((r) => r.method === "POST" && /\/plans$/.test(r.url))
    .map((r) => (r.body as { command: string[] }).command);
  return [...new Map(commands.map((c) => [JSON.stringify(c), c])).values()];
}

async function fetchRecording(): Promise<Recording> {
  const response = await fetch(to("/demo-recording.json.gz"));
  if (!response.ok)
    throw new Error(`The demo recording is missing (${response.status})`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  // A host that serves the file with Content-Encoding has already unpacked it.
  const packed = bytes[0] === 0x1f && bytes[1] === 0x8b;
  const body = packed
    ? new Response(
        new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip")),
      )
    : new Response(bytes);
  return body.json();
}

/**
 * The client the app uses: the server, or the mock with `?mock` or `VITE_SQB_MOCK=1`.
 * With the mock, `?as=<role>`, `?events=none|all` and `?live=reconnecting|offline`
 * adjust it for demos, `?awkward` stretches every list to thousands of rows with very long
 * names, for the layout test, `?calm` reports nothing needing attention, `?large` swaps in a catalog the size of a real project, `?huge` one
 * of about 10,000 nodes in nested folders (`?huge=5000` the same folders with half the nodes), for the Overview's and the folder view's performance budgets,
 * `?secrets` runs the location without the orders API's key (`?secrets=sink` also without a sink's secret), `?still` keeps runs from advancing on their own, `?signin=password` signs people in with
 * passwords instead of SSO, `?serviceaccounts=none` starts with no service accounts, and `?folders` draws job graphs by folder.
 */
export function createClient(
  search: URLSearchParams,
  onUnauthorized: () => void = () => {},
  onUnavailable?: () => void,
): ApiClient {
  if (DEMO) {
    const client = createHttpClient({
      onUnauthorized,
      fetch: replayFetch(loadRecording),
      changes: new LocalChangeBus(),
    });
    const supports = client.supports;
    return Object.assign(client, {
      supports: (method: keyof ApiClient) =>
        !DEMO_OFF.has(method) && supports(method),
    });
  }
  if (!search.has("mock") && import.meta.env.VITE_SQB_MOCK !== "1")
    return createHttpClient({ onUnauthorized, onUnavailable });
  const role = search.get("as");
  const events = search.get("events");
  const live = search.get("live");
  const mock = new MockApiClient({
    role: ROLES.find((r) => r === role),
    events: EVENTS.find((e) => e === events),
    connection: LIVE.find((l) => l === live),
    still: search.has("still"),
    signIn: search.get("signin") === "password" ? "password" : undefined,
    serviceAccounts:
      search.get("serviceaccounts") === "none" ? "none" : undefined,
    jobGraphFolders: search.has("folders"),
  });
  // `?summary`: the large project with a plan shaped like a large real one's summary (CHI-1563).
  const summary = search.has("summary");
  // `?costs`: the Cost page's reads and selections answered by a large Snowflake project (cost-project.ts).
  const costed = search.has("costs") ? costProject(mock) : mock;
  const sized = search.has("huge")
    ? hugeProject(costed, Number(search.get("huge")) || undefined)
    : search.has("tangled")
      ? tangledProject(costed)
      : // `?loops`: folders that read each other like a large real project's; `?loops=worst`: one loop takes most of them.
        search.has("loops")
        ? loopsProject(costed, { worst: search.get("loops") === "worst" })
      : search.has("large") || summary
        ? largeProject(costed, { summary })
        : costed;
  // `?clone`: every clone job plans the whole project, so `?huge=2600&clone` previews a large clone (clone-plan.ts).
  const cloned = search.has("clone") ? cloneProject(sized, search.has("huge")) : sized;
  const secrets = search.has("secrets")
    ? missingSecrets(cloned, { sink: search.get("secrets") === "sink" })
    : cloned;
  const stretched = search.has("awkward") ? awkward(secrets) : secrets;
  const quiet = search.has("calm") ? calm(stretched) : stretched;
  // `?lost`: a lost run still blocks nodes another run failed for, until someone confirms it stopped (lost-run.ts).
  const blocked = search.has("lost") ? lostRun(quiet) : quiet;
  // `?stopped`: a run whose command failed before any node started, with its error and advice; `=code` or `=old` for older servers (stopped-run.ts).
  const stopped = search.has("stopped") ? stoppedRun(blocked, search.get("stopped")) : blocked;
  // `?deepgroup`: a job group of twelve stages with long job names, planned member by member (deep-group.ts).
  const deep = search.has("deepgroup") ? deepGroup(stopped, { clean: search.get("deepgroup") === "clean" }) : stopped;
  // `?scenario=<name>`: the shop location's sync, test and check-ins, and the live feed, in one state of the sync-controls proposal.
  const scenario = mockScenario(search);
  return countedReads(scenario ? syncScenario(deep, scenario) : deep);
}

/** The mock is in use: `?mock`, or `VITE_SQB_MOCK=1`. */
export function isMock(search: URLSearchParams): boolean {
  return !DEMO && (search.has("mock") || import.meta.env.VITE_SQB_MOCK === "1");
}

/** The sync-controls scenario `?scenario=` names, with the mock in use; null otherwise. */
export function mockScenario(search: URLSearchParams): SyncScenario | null {
  if (!isMock(search)) return null;
  const name = search.get("scenario");
  return SYNC_SCENARIOS.find((s) => s === name) ?? null;
}

/** Calls to each mock client method so far, by name, for the browser suite's work budgets. */
const mockReads: Record<string, number> = {};

/** The mock client, counting each method call in `mockReads` (also `window.__sqbMockReads`). */
function countedReads(client: ApiClient): ApiClient {
  (globalThis as { __sqbMockReads?: Record<string, number> }).__sqbMockReads =
    mockReads;
  return new Proxy(client, {
    get(target, name, receiver) {
      const value = Reflect.get(target, name, receiver);
      if (typeof value !== "function" || typeof name !== "string") return value;
      return (...args: unknown[]) => {
        mockReads[name] = (mockReads[name] ?? 0) + 1;
        return value.apply(target, args);
      };
    },
  });
}
