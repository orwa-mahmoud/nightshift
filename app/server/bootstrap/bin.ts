#!/usr/bin/env node
import { parseArgs } from "node:util";
import { startApp } from "./start.js";
import { loadConfig } from "../infrastructure/config.js";
import { openInBrowser } from "../infrastructure/browser.js";
import { AUTH } from "../../contracts/api.js";
import { CATALOG_MCP_PATH } from "../../contracts/catalog.js";
import { PLUGIN_INSTALL_URL } from "../../contracts/plugin.js";

const HELP = `Usage: nightshift-agents [--port <number>] [--no-open]

Starts the Nightshift app on this computer and opens it in your browser.
An agent on this computer uses the catalog over MCP at ${CATALOG_MCP_PATH}, with the
header ${AUTH.headerName} and the key from the link the command prints.

  --port <number>  the first port to try (the next free one is used when it is taken)
  --no-open        print the link without opening the browser
  --help           show this help
`;

const main = async (): Promise<void> => {
  const { values } = parseArgs({
    options: {
      port: { type: "string" },
      "no-open": { type: "boolean", default: false },
      help: { type: "boolean", default: false },
    },
  });
  if (values.help) {
    process.stdout.write(HELP);
    return;
  }
  const port = values.port === undefined ? undefined : Number.parseInt(values.port, 10);
  if (port !== undefined && (!Number.isInteger(port) || port < 0 || port > 65_535)) {
    process.stderr.write(`--port must be a number from 0 to 65535, got "${values.port ?? ""}"\n`);
    process.exitCode = 2;
    return;
  }
  const config = loadConfig({ ...(port === undefined ? {} : { port }), openBrowser: !values["no-open"] });
  const running = await startApp(config, { logger: { level: "warn" } });
  process.stdout.write(`Nightshift is running at ${running.url}\nOpen it with this link (it signs this browser in):\n${running.openUrl}\n`);
  process.stdout.write(
    `An agent on this computer reaches the catalog at ${running.url}${CATALOG_MCP_PATH} with the header ${AUTH.headerName} and the key from that link.\n`,
  );
  if (!running.plugin.installed) {
    process.stdout.write(`The Nightshift plugin is not installed yet. Install it in your agent, then reload the page: ${PLUGIN_INSTALL_URL}\n`);
  }
  if (config.openBrowser) {
    openInBrowser(running.openUrl, {
      info: () => undefined,
      warn: (context, message) => process.stderr.write(`${message}: ${String((context as { err?: unknown }).err)}\n`),
      error: (context, message) => process.stderr.write(`${message}: ${String((context as { err?: unknown }).err)}\n`),
    });
  }
  const stop = (): void => {
    const stopping = running.runningScheduledPrompts();
    if (stopping.length > 0) process.stdout.write(`Closing the app stops these scheduled runs: ${stopping.join(", ")}\n`);
    running.close().then(
      () => process.exit(0),
      (error: unknown) => {
        process.stderr.write(`stopping failed: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`);
        process.exit(1);
      },
    );
  };
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
};

main().catch((error: unknown) => {
  process.stderr.write(`Nightshift could not start: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`);
  process.exitCode = 1;
});
