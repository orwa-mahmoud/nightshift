import { existsSync } from "node:fs";
import { dirname, join } from "node:path";

/**
 * The programs the release tools run, each by an absolute path, so no folder on the caller's PATH
 * decides which binary packs or publishes a release.
 */

/** The system tar, at the path macOS and Linux both install it. */
export const tar = "/usr/bin/tar";

/** Where npm's command-line script sits beside a Node install: `lib/node_modules` on macOS and Linux, `node_modules` on Windows. */
const npmScripts = (): string[] => {
  const bin = dirname(process.execPath);
  return [join(bin, "..", "lib", "node_modules", "npm", "bin", "npm-cli.js"), join(bin, "node_modules", "npm", "bin", "npm-cli.js")];
};

/** The program and arguments that run npm with `args`, through the npm bundled with the Node running the tool. */
export const npm = (args: readonly string[]): [string, string[]] => {
  const script = npmScripts().find((candidate) => existsSync(candidate));
  if (script === undefined) throw new Error(`no npm beside the Node at ${process.execPath}; looked at ${npmScripts().join(", ")}`);
  return [process.execPath, [script, ...args]];
};

