import { spawn } from "node:child_process";
import type { Logger } from "../application/ports.js";

const openerFor = (platform: NodeJS.Platform, url: string): { command: string; args: string[] } => {
  if (platform === "darwin") return { command: "open", args: [url] };
  if (platform === "win32") return { command: "cmd", args: ["/c", "start", "", url] };
  return { command: "xdg-open", args: [url] };
};

/** Opens the URL in the person's default browser; a failure is logged and the printed link still works. */
export const openInBrowser = (url: string, logger: Logger, platform: NodeJS.Platform = process.platform): void => {
  const { command, args } = openerFor(platform, url);
  const child = spawn(command, args, { detached: true, stdio: "ignore" });
  child.on("error", (error) => { logger.warn({ err: error, command }, "opening the browser failed; open the printed link instead"); });
  child.unref();
};
