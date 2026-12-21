import { execFileSync } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";
import openapiTS, { astToString } from "openapi-typescript";

const shared = process.argv.includes("--dagnet");
const destination = new URL(shared ? "../../../ui/node_modules/@sqlstack/dagnet-ui/src/schema.d.ts" : "../src/schema.d.ts", import.meta.url);
const executable = shared ? process.env.DAGNET_FIXTURE_HOST ?? "fixture-host" : process.env.SQLBUILD_EXECUTABLE ?? "sqb";
const document = execFileSync(executable, shared ? ["--openapi"] : ["server", "--openapi"], {
  encoding: "utf8",
  maxBuffer: 16 * 1024 * 1024,
});
const contract = JSON.parse(document);
// Shared views consume response models. Each host owns the routes and session headers.
if (shared) contract.paths = {};
const command = "npm run generate";
const source = shared ? "fixture-host --openapi" : "sqb server --openapi";
const generated = `// Generated from ${source}. Run ${command}; do not edit.\n`
  + astToString(await openapiTS(contract));
if (shared || process.argv.includes("--check")) {
  if (await readFile(destination, "utf8") !== generated) {
    throw new Error(`Control types are stale; rebuild ${executable} and run ${command}.`);
  }
  console.log("Control client matches the native OpenAPI contract.");
} else {
  await writeFile(destination, generated);
  console.log("Control client generated from the native OpenAPI contract.");
}
