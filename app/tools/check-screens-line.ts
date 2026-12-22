/**
 * Checks the checkout's app version and contract against the published screens the plugin names in
 * `runtime/ui-release.tsv`:
 *
 *   node tools/check-screens-line.ts
 *
 * Exit 0 when the version may be released, 1 with what to do.
 */
import { readFileSync } from "node:fs";
import { checkoutContract, readPin, screensPinFile, versions } from "./package.ts";
import { lineProblem } from "./screens-line.ts";

const { version, contract } = readPin(readFileSync(screensPinFile, "utf8"));
const next = { version: versions().app, contract: checkoutContract() };
const problem = contract === undefined ? undefined : lineProblem(next, { version, contract });
if (problem === undefined) {
  process.stdout.write(`screens ${next.version} may be released after ${version}\n`);
} else {
  process.stderr.write(`${problem}\n`);
  process.exitCode = 1;
}
