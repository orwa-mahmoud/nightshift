/** The plugin's `ns` refused or failed; its own message is in `stderr`. */
export class NsCommandError extends Error {
  constructor(
    readonly args: readonly string[],
    readonly cwd: string,
    readonly stderr: string,
    cause: unknown,
  ) {
    super(`ns ${args.join(" ")} failed in ${cwd}: ${stderr.trim() || String(cause)}`, { cause });
    this.name = "NsCommandError";
  }
}
