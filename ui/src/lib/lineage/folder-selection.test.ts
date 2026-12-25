import { describe, expect, it } from "vitest";
import type { CatalogNode } from "$lib/api";
import { viewFields } from "$lib/build-area/labels";
import {
  fitOpenFolders,
  folderTree,
  foldersInScope,
  scopeGraph,
} from "@sqlstack/dagnet-ui/lineage/folder-graph";
import {
  coveredFolders,
  folderTerms,
  holdsTerms,
  inSelection,
  lineageGraph,
  selectionStubs,
  stubLabel,
  withTerms,
} from "./folder-selection";

function node(
  key: string,
  path: string,
  upstream: string[] = [],
  extra: Partial<CatalogNode> = {},
): CatalogNode {
  const kind = key.startsWith("source:") ? "source" : "table";
  return {
    key,
    kind,
    path,
    ...viewFields({ kind, materialization: null, path }),
    upstream,
    group: null,
    tags: [],
    stale: [],
    lastOutcome: null,
    lastBuild: { builtAt: "2026-11-07T06:00:00Z" },
    ...extra,
  } as CatalogNode;
}

const nodes = [
  node("source:shop__orders", "sql/sources/shop.yml"),
  node("source:shop__customers", "sql/sources/shop.yml"),
  node("model:stg_orders", "sql/models/staging/shop/stg_orders.sql", [
    "source:shop__orders",
  ]),
  node("model:stg_customers", "sql/models/staging/crm/stg_customers.sql", [
    "source:shop__customers",
  ]),
  node(
    "model:orders",
    "sql/models/marts/orders.sql",
    ["model:stg_orders", "model:stg_customers"],
    {
      stale: [
        { reason: "behind", upstream: [], detail: "", since: "" },
      ] as CatalogNode["stale"],
    },
  ),
  node("model:order_totals", "sql/models/marts/order_totals.sql", [
    "model:orders",
  ]),
  node("model:inventory", "sql/models/inventory/inventory.sql", [
    "model:orders",
  ]),
  node("model:inventory_daily", "sql/models/inventory/inventory_daily.sql", [
    "model:inventory",
  ]),
];
const tree = folderTree(nodes);

const keysIn = (...folders: string[]) =>
  new Set(
    nodes.filter((n) => inSelection(tree, n.key, folders)).map((n) => n.key),
  );

describe("folders and the selection", () => {
  it("finds the outermost folders a selection holds whole, and none when it holds them all", () => {
    expect(coveredFolders(tree, keysIn("marts"))).toEqual(["marts"]);
    // Half of `staging`: only the subfolder it holds whole.
    expect(coveredFolders(tree, keysIn("staging/shop"))).toEqual([
      "staging/shop",
    ]);
    // One of inventory's two nodes covers no folder, so the selection isn't made of folders: none.
    expect(
      coveredFolders(tree, new Set([...keysIn("marts"), "model:inventory"])),
    ).toEqual([]);
    // A key the catalog doesn't list, such as an audit's, is never drawn and leaves the scope alone.
    expect(
      coveredFolders(
        tree,
        new Set([...keysIn("marts"), "audit:orders_have_totals"]),
      ),
    ).toEqual(["marts"]);
    expect(coveredFolders(tree, new Set(nodes.map((n) => n.key)))).toEqual([]);
  });

  it("selects a folder by its directory, or by its nodes' names where the directory says less", () => {
    const terms = folderTerms(nodes, tree);
    expect(terms("marts")).toEqual(["path:sql/models/marts"]);
    expect(terms("staging/shop")).toEqual(["path:sql/models/staging/shop"]);
    // Sources share one file, which `path:` cannot name.
    expect(terms("sources/shop")).toEqual(["shop__orders", "shop__customers"]);
  });

  it("adds and takes out terms, keeping what was typed", () => {
    expect(withTerms("tag:daily", ["path:sql/models/marts"], true)).toBe(
      "tag:daily path:sql/models/marts",
    );
    expect(
      withTerms(
        "tag:daily  path:sql/models/marts",
        ["path:sql/models/marts"],
        false,
      ),
    ).toBe("tag:daily");
    expect(
      holdsTerms("tag:daily path:sql/models/marts", ["path:sql/models/marts"]),
    ).toBe(true);
    expect(
      holdsTerms("+path:sql/models/marts", ["path:sql/models/marts"]),
    ).toBe(false);
    expect(holdsTerms("", [])).toBe(false);
  });
});

describe("stubs for lineage outside the selected nodes", () => {
  it("counts distinct upstream and downstream nodes per outermost folder", () => {
    const stubs = selectionStubs(nodes, tree, keysIn("marts"));
    expect(
      stubs.map((s) => [s.direction, s.folder, s.count, s.targets]),
    ).toEqual([
      ["downstream", "inventory", 1, ["model:orders"]],
      ["upstream", "staging", 2, ["model:orders"]],
    ]);
    expect(stubLabel(stubs[1])).toBe("+2 upstream in staging");
    expect(selectionStubs(nodes, tree, new Set())).toEqual([]);
  });
});

describe("lineage graph", () => {
  it("draws every node when nothing is selected", () => {
    const graph = lineageGraph(nodes, {
      grouped: false,
      open: new Set(),
      tree,
    });
    expect(graph.nodes).toHaveLength(nodes.length);
  });

  it("draws the nodes it is given and nothing around them", () => {
    const marts = nodes.filter((n) => keysIn("marts").has(n.key));
    const graph = lineageGraph(marts, {
      grouped: false,
      open: new Set(),
      scope: ["marts"],
      tree: folderTree(marts),
    });
    expect(graph.nodes.map((n) => n.id)).toEqual([
      "model:orders",
      "model:order_totals",
    ]);
    expect(graph.edges.map((e) => e.id)).toEqual([
      "model:orders-model:order_totals",
    ]);
  });

  it("narrows to out-of-date nodes without stubs", () => {
    const graph = lineageGraph(nodes, {
      grouped: false,
      open: new Set(),
      staleOnly: true,
      tree,
    });
    expect(graph.nodes.map((n) => n.id)).toEqual(["model:orders"]);
    expect(graph.edges).toEqual([]);
  });
});

describe("the selection", () => {
  it("draws only the selected nodes, with stubs for lineage outside them", () => {
    const graph = lineageGraph(nodes, {
      grouped: false,
      open: new Set(),
      selected: new Set(["model:orders", "model:inventory"]),
      tree,
    });
    expect(graph.nodes.map((n) => n.id)).toEqual([
      "model:orders",
      "model:inventory",
      "stub:downstream:inventory",
      "stub:downstream:marts",
      "stub:upstream:staging",
    ]);
    expect(graph.edges.map((e) => e.id).sort()).toEqual([
      "model:inventory-stub:downstream:inventory",
      "model:orders-model:inventory",
      "model:orders-stub:downstream:marts",
      "stub:upstream:staging-model:orders",
    ]);
  });
});

describe("one rule at every scope", () => {
  const flat = (n: number, folder: string) =>
    Array.from({ length: n }, (_, i) =>
      node(
        `model:${folder.replace(/\//g, "_")}_${i}`,
        `sql/models/${folder}/m${i}.sql`,
      ),
    );
  // The same shape twice: once as a whole project, once inside a `marts` folder of a larger project.
  const shape = (prefix: string) => [
    ...flat(90, `${prefix}core`),
    ...flat(70, `${prefix}finance`),
  ];
  const project = [
    ...shape("marts/"),
    node("model:marts_top", "sql/models/marts/top.sql"),
    ...flat(40, "staging"),
  ];
  const ids = (g: {
    nodes: { id: string; type?: string; parentId?: string }[];
  }) =>
    g.nodes
      .filter((n) => n.type !== "stub")
      .map(
        (n) =>
          `${n.type}:${n.id.replace("marts/", "").replace("model:marts_", "model:").replace("model:martstop", "model:top")}`,
      )
      .sort();

  const within = (...folders: string[]) =>
    project.filter((n) => inSelection(folderTree(project), n.key, folders));

  it("draws a folder the selection holds as the default view draws the same nodes: subfolders closed, own nodes as cards", () => {
    const alone = shape("");
    const defaultView = lineageGraph(alone, {
      grouped: alone.length > 150,
      open: new Set(),
    });
    const marts = within("marts");
    const filtered = lineageGraph(marts, {
      grouped: true,
      open: new Set(),
      scope: ["marts"],
      tree: folderTree(marts),
    });
    // The folder's own node is a card at the top of the scope.
    expect(ids(filtered)).toEqual(["asset:model:top", ...ids(defaultView)]);
    expect(ids(defaultView)).toEqual([
      "folder:group:core",
      "folder:group:finance",
    ]);
  });

  it("draws a small scope node by node and a large one by folder", () => {
    expect(scopeGraph(flat(150, "orders"), { open: new Set() }).grouped).toBe(
      false,
    );
    expect(scopeGraph(flat(151, "orders"), { open: new Set() }).grouped).toBe(
      true,
    );
  });

  it("opens every folder in scope up to the drawing cap, and says which it held back", () => {
    const t = folderTree(project);
    const every = foldersInScope(t, ["marts"]);
    expect(fitOpenFolders(t, every, { scope: ["marts"] })).toMatchObject({
      held: [],
      count: 1 + 2 + 160,
    });
    const capped = fitOpenFolders(t, every, { scope: ["marts"], cap: 100 });
    expect(capped.granted.size).toBe(1);
    expect(capped.held).toHaveLength(1);
    expect(capped.count).toBeLessThanOrEqual(100);
  });

  it("draws several folders the selection holds as a box each, with their contents closed", () => {
    // Without finance, the selection's own tree merges `marts` into `marts/core`; the box keeps its name.
    const held = within("marts/core", "staging");
    const g = lineageGraph(held, {
      grouped: true,
      open: new Set(),
      scope: ["marts/core", "staging"],
      tree: folderTree(held),
    });
    expect(
      g.nodes
        .filter((n) => n.type === "folderBox")
        .map((n) => n.id)
        .sort(),
    ).toEqual(["folder:marts/core", "folder:staging"]);
  });
});
