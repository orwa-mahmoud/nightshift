import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { byCodeUnit } from "./order.ts";

/**
 * The digest of the app's contract: SHA-256 over each contract file's name, a line break and its
 * text with `\n` line endings, in name order. The core computes the same digest of the contract compiled into it, so a
 * build of the screens says which core it works with.
 */
export const contractDigest = (folder: string): string => {
  const hash = createHash("sha256");
  const names = readdirSync(folder).filter((name) => name.endsWith(".ts") && !name.endsWith(".test.ts")).sort(byCodeUnit);
  for (const name of names) {
    hash.update(`${name}\n`);
    hash.update(readFileSync(join(folder, name), "utf8").replaceAll("\r\n", "\n"));
  }
  return hash.digest("hex");
};
