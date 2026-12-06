import type { SignInState } from "../../../contracts/agents.js";
import { SIGN_IN_STATES } from "../../../contracts/agents.js";
import { textOrNull } from "../text.js";

export interface HostFacts {
  readonly host: string;
  readonly cli: string;
  readonly installed: boolean;
  readonly version: string | null;
  readonly signedIn: SignInState;
  readonly models: readonly string[];
}

const DEFAULT_MODEL = "default";

/**
 * Reads `ns hosts`: blocks of `key value` lines, one block per host, `model <id>` once per model.
 * A model line of only `default` means the CLI keeps its own default, so it lists no model.
 */
/** One host's block: its first value for each key, and every model it lists once. */
const readBlock = (block: string): { readonly fields: ReadonlyMap<string, string>; readonly models: readonly string[] } => {
  const fields = new Map<string, string>();
  const models: string[] = [];
  for (const raw of block.split("\n")) {
    const line = raw.trim();
    if (line === "") continue;
    const space = line.indexOf(" ");
    const key = space === -1 ? line : line.slice(0, space);
    const value = space === -1 ? "" : line.slice(space + 1).trim();
    if (key !== "model") {
      if (!fields.has(key)) fields.set(key, value);
      continue;
    }
    const id = value.split(/\s+/)[0] ?? "";
    if (id !== "" && id !== DEFAULT_MODEL && !models.includes(id)) models.push(id);
  }
  return { fields, models };
};

const signInOf = (value: string | undefined): SignInState =>
  value === SIGN_IN_STATES.yes || value === SIGN_IN_STATES.no ? value : SIGN_IN_STATES.unknown;

export const parseHostsOutput = (text: string): HostFacts[] => {
  const hosts: HostFacts[] = [];
  for (const block of text.split(/\n\s*\n/)) {
    const { fields, models } = readBlock(block);
    const host = textOrNull(fields.get("host"));
    if (host === null) continue;
    hosts.push({
      host,
      cli: fields.get("cli") ?? host,
      installed: fields.get("installed") === "yes",
      version: textOrNull(fields.get("version")),
      signedIn: signInOf(fields.get("signed-in")),
      models,
    });
  }
  return hosts;
};

/** True when `version` is at least `minimum`, comparing dotted numbers. */
export const versionAtLeast = (version: string, minimum: string): boolean => {
  const parts = (value: string) => value.split(".").map((part) => Number.parseInt(part, 10) || 0);
  const a = parts(version);
  const b = parts(minimum);
  for (let i = 0; i < Math.max(a.length, b.length); i += 1) {
    const difference = (a[i] ?? 0) - (b[i] ?? 0);
    if (difference !== 0) return difference > 0;
  }
  return true;
};
