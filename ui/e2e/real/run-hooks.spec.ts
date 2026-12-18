import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { RealServer } from "./server";

// Project run hooks on a real server, where each member of a group runs as its own build. The first member fails,
// and every node of the second reads from the failed one, so the second member's build holds all of them back.
// Its post_run hooks must still run and see the run as failed, so a hook that alerts on failure hears of it.
test.describe.configure({ mode: "serial" });

let server: RealServer;
let groupRun: string;
let log: string;
let unreachable: string;

test.beforeAll(async () => {
  test.setTimeout(300_000);
  server = new RealServer({
    projectToml: `[targets.dev.execution_limits]\nmax_duration = "20s"\n\n[hooks]\npre_run = ['python("record_phase", phase: "pre_run")']\npost_run = ['python("record_phase", phase: "post_run")']\n`,
  });
  log = join(server.dir, "..", "run_hooks.log");
  unreachable = join(server.dir, "..", "alerts_unreachable");
  server.write(
    "sql/hooks/python/record_phase.py",
    `import os\n\nfrom sqlbuild.hooks import hook\n\n\n@hook\ndef record_phase(ctx, phase):\n    """Record which run reached this phase, and whether it failed."""\n    with open(${JSON.stringify(log)}, "a") as handle:\n        handle.write(f"{ctx.run_id} {phase} {ctx.run_failed}\\n")\n    if phase == "post_run" and os.path.exists(${JSON.stringify(unreachable)}):\n        raise RuntimeError("the alert channel is unreachable")\n`,
  );
  server.write(
    "sql/models/hooked/invalid_shipments.sql",
    `MODEL (description "Shipments that fail to cast", materialized table);\n\nSELECT CAST('late' AS INTEGER) AS shipment_id\n`,
  );
  server.write(
    "sql/models/hooked/shipment_alerts.sql",
    `MODEL (description "Alerts from the shipments", materialized table);\n\nSELECT shipment_id FROM __ref("invalid_shipments")\n`,
  );
  server.write(
    "orchestration/jobs/shipments_job.toml",
    `name = "shipments_job"\ndescription = "Builds the shipments"\nselect = "invalid_shipments"\n`,
  );
  server.write(
    "orchestration/jobs/shipment_alerts_job.toml",
    `name = "shipment_alerts_job"\ndescription = "Builds the shipment alerts"\nselect = "shipment_alerts"\n`,
  );
  // Exports far slower than the target's 20 s limit, so the limit stops the build.
  server.write(
    "python/nodes/slow_export/asset.py",
    `import time\n\nfrom sqlbuild.assets import asset\n\n\n@asset(description="Exports shipments, far slower than the build allows.")\ndef slow_export(ctx):\n    time.sleep(300)\n`,
  );
  server.write(
    "orchestration/jobs/slow_export_job.toml",
    `name = "slow_export_job"\ndescription = "Exports shipments too slowly"\nselect = "slow_export"\n`,
  );
  server.write(
    "orchestration/job_groups/shipments_job_group.toml",
    `name = "shipments_job_group"\ndescription = "Shipments, then their alerts"\njobs = ["shipments_job", "shipment_alerts_job"]\n`,
  );
  await server.up();
  groupRun = server.startGroupRun("shipments_job_group");
  await server.until(
    "the group run to end",
    async () =>
      !["queued", "launched", "running"].includes(
        (await server.status(groupRun)) ?? "queued",
      ),
  );
});

test.afterAll(async () => {
  await server?.down();
});

/** Each phase the hooks ran, as `phase run_failed`, in order: with one worker, members run one after the other. */
const phases = () =>
  readFileSync(log, "utf8")
    .split("\n")
    .filter(Boolean)
    .map((line) => line.split(" ").slice(1).join(" "));

test("a member whose every node waits on a failed member still runs post_run, and sees the run failed", async () => {
  const members = await server.members(groupRun);
  expect(
    Object.fromEntries(
      members.map((member) => [member.job_key, member.status]),
    ),
    server.tail(),
  ).toEqual({ shipments_job: "failed", shipment_alerts_job: "blocked" });
  expect(
    phases(),
    "the blocked member hears of the failure that blocked it",
  ).toEqual([
    "pre_run False",
    "post_run True",
    "pre_run False",
    "post_run True",
  ]);
});

test("a post_run failure after the limit stopped the build is on the run's record beside the build's own error", async () => {
  writeFileSync(unreachable, "");
  const runId = server.startGroupRun("slow_export_job");
  await server.until(
    "the slow export to end",
    async () =>
      !["queued", "launched", "running"].includes(
        (await server.status(runId)) ?? "queued",
      ),
  );
  const run = (await server.runs()).find((r) => r.run_id === runId)!;
  expect(run.status, server.tail()).toBe("failed");
  expect(run.failure?.code, "the build's own error stays the cause").toBe(
    "ExecutionDurationLimitError",
  );
  expect(run.status_reason ?? "", server.tail()).toMatch(
    /^Build exceeded the configured execution duration .* post_run failed: .*the alert channel is unreachable$/,
  );
});
