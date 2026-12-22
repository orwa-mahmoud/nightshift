/**
 * The rule that lets `nightshift-agents` name its screens by a version range: every version of one
 * minor line (`0.3.x`) is built for the same core contract, and a new contract starts a new line.
 */

export interface Screens {
  readonly version: string;
  /** The digest of the contract they are built for. */
  readonly contract: string;
}

const line = (version: string): string => version.split(".").slice(0, 2).join(".");

/** The npm range that takes every version of `version`'s line from it on, and no other line. */
export const lineRange = (version: string): string => `~${version}`;

/** Why `next` may not be released after `published`; undefined when it may. */
export const lineProblem = (next: Screens, published: Screens): string | undefined => {
  if (next.version === published.version || next.contract === published.contract || line(next.version) !== line(published.version)) return undefined;
  const [major = "0", minor = "0"] = next.version.split(".");
  const wanted = `${major}.${String(Number(minor) + 1)}.0`;
  return `screens ${next.version} are built for another core contract than the published ${published.version}, and an install that takes ${line(next.version)}.x would get screens its core cannot use; release them as ${wanted}: land a commit that changes only files under app/ and ends with "Release-As: ${wanted}"`;
};
