import { spawn } from "node:child_process";
import type { DiffReader } from "../application/runs/diff-reader.js";

/** The longest patch the app reads; a longer one is cut and marked as cut. */
export const DIFF_LIMIT_BYTES = 512 * 1024;
/** The person's own Git, found on their PATH as their shell finds it, like every agent CLI the app runs. */
export const GIT_COMMAND = "git";
/** How long one Git command may take before it is stopped. */
const GIT_TIMEOUT_MS = 20_000;

/** Runs one read-only Git command and keeps at most `limit` bytes of its output. */
const git = (cwd: string, args: readonly string[], limit: number): Promise<{ text: string; cut: boolean }> =>
  new Promise((resolve, reject) => {
    const child = spawn(GIT_COMMAND, ["-C", cwd, ...args], { stdio: ["ignore", "pipe", "pipe"] });
    const chunks: Buffer[] = [];
    let size = 0;
    let cut = false;
    let stderr = "";
    const timer = setTimeout(() => child.kill("SIGTERM"), GIT_TIMEOUT_MS);
    child.stdout.on("data", (chunk: Buffer) => {
      if (cut) return;
      if (size + chunk.length > limit) {
        chunks.push(chunk.subarray(0, limit - size));
        cut = true;
        child.kill("SIGTERM");
        return;
      }
      chunks.push(chunk);
      size += chunk.length;
    });
    child.stderr.on("data", (chunk: Buffer) => {
      stderr = (stderr + chunk.toString("utf8")).slice(-2000);
    });
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(new Error(`git ${args.join(" ")} could not start in ${cwd}: ${error.message}`, { cause: error }));
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      if (code !== 0 && !cut) {
        reject(new Error(`git ${args.join(" ")} failed in ${cwd} (exit ${code === null ? "signal" : String(code)}): ${stderr.trim()}`));
        return;
      }
      resolve({ text: Buffer.concat(chunks).toString("utf8"), cut });
    });
  });

export const gitDiffReader: DiffReader = {
  async mergeBase(cwd, branch) {
    return (await git(cwd, ["merge-base", "HEAD", branch], DIFF_LIMIT_BYTES)).text.trim();
  },
  async diff(cwd, base, branch) {
    const range = `${base}...${branch}`;
    const stat = await git(cwd, ["diff", "--stat", range], DIFF_LIMIT_BYTES);
    const patch = await git(cwd, ["diff", range], DIFF_LIMIT_BYTES);
    return { stat: stat.text, patch: patch.text, truncated: patch.cut };
  },
};
