<!-- generated-by: sqlbuild skills -->

# Web UI

> Explore lineage, inspect compiled SQL and checks, preview plans, follow run timelines, and operate jobs in the browser.

Online: https://sqlbuild.com/docs/concepts/ui/

The SQLBuild Web UI gives you a browser workspace over your project — locally with
[`sqb dev`](../cli/dev.md) (no sign-in or setup) or shared across your team with
[`sqb server`](orchestration/server.md). You can also click through a hosted
read-only [live demo](https://sqlbuild.com/demo/) built from DuckShop.

```bash
sqb dev
```

## Overview and health

**Overview** summarizes target health, attention items (such as stale downstream models or failing
checks), build status by folder, recent deploys, and upcoming job activity.

## Interactive lineage

**Lineage** renders the project DAG with live node status. Filter with the same
[selector syntax](selectors.md) as the CLI (such as `+fct_campaign_spend+`), inspect
upstream and downstream impact, copy the equivalent `sqb build` command, or launch a build directly.

## Catalog and SQL inspection

**Catalog** lists every model, source, seed, function, and check. Opening a model shows its row
count, build duration, audit pass rate, raw and compiled SQL, column schema, column lineage, run
history, and participating jobs.

## Plan previews and ad-hoc runs

**Plan** previews what a `build`, `test`, `seed`, `audit`, `freshness`, `load`, `clone`, or
`janitor` command will do before launching it. Builds and clones plan against synced warehouse
metadata, so previewing them never wakes a suspended warehouse; a janitor's plan reads the live
warehouse. See [Plans and ad-hoc runs](orchestration/ui.md#plan-builds)
for permission rules, rerun shortcuts, and API endpoints.

## Run timelines and logs

Opening any run in **Runs** shows a per-node waterfall timeline, graph view, structured event log,
and every SQL statement executed — with one-click **Rerun** for failed or skipped nodes.

## Next steps

    Offline build previews, ad-hoc commands, reruns, and flag permissions.
    Health verdicts, attention items, warehouse sync, and published SQL.
    Run the Web UI and scheduler locally with sqb dev.
    Deploy sqb server with auth, roles, and workers.
