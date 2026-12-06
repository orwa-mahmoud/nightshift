import { parseArgs } from "node:util";
import { AUTH } from "../../contracts/api.js";
import { CATALOG_MCP_PATH } from "../../contracts/catalog.js";
import { PLUGIN_INSTALL_URL } from "../../contracts/plugin.js";
import { openInBrowser } from "../infrastructure/browser.js";
import { loadConfig } from "../infrastructure/config.js";
import { startApp } from "./start.js";

const HELP = `Usage: nightshift-agents [--port <number>] [--no-open]

Starts the Nightshift app on this computer and opens it in your browser.
An agent on this computer uses the catalog over MCP at ${CATALOG_MCP_PATH}, with the
header ${AUTH.headerName} and the key from the link the command prints.

  --port <number>  the first port to try (the next free one is used when it is taken)
  --no-open        print the link without opening the browser
  --help           show this help
`;

const MAX_PORT = 65_535;
/** The exit code for a command line the app cannot use. */
export const USAGE_EXIT_CODE = 2;

/** What the command reads from and writes to: the process itself, or a test's stand-in. */
export interface CliIo {
  readonly args: readonly string[];
  readonly env: Readonly<Record<string, string | undefined>>;
  readonly platform: NodeJS.Platform;
  readonly out: (text: string) => void;
  readonly err: (text: string) => void;
  /** Hands over what closing the app does, for when the person asks it to close. */
  readonly onStopRequest: (stop: () => void) => void;
  readonly exit: (code: number) => void;
}

/** An error as the terminal should show it: its stack when it has one. */
export const describeError = (error: unknown): string => (error instanceof Error ? (error.stack ?? error.message) : String(error));

const parsePort = (value: string | undefined): number | undefined | null => {
  if (value === undefined) return undefined;
  const port = Number.parseInt(value, 10);
  return Number.isInteger(port) && port >= 0 && port <= MAX_PORT ? port : null;
};

/** Runs `nightshift-agents`; resolves with the exit code once it has answered, or once the app is up. */
export const runCli = async (io: CliIo): Promise<number> => {
  const { values } = parseArgs({
    args: [...io.args],
    options: {
      port: { type: "string" },
      "no-open": { type: "boolean", default: false },
      help: { type: "boolean", default: false },
    },
  });
  if (values.help) {
    io.out(HELP);
    return 0;
  }
  const port = parsePort(values.port);
  if (port === null) {
    io.err(`--port must be a number from 0 to ${String(MAX_PORT)}, got "${values.port ?? ""}"\n`);
    return USAGE_EXIT_CODE;
  }
  const config = loadConfig({ ...(port === undefined ? {} : { port }), openBrowser: !values["no-open"] }, io.env, io.platform);
  const running = await startApp(config, { logger: { level: "warn" }, env: io.env });
  io.out(`Nightshift is running at ${running.url}\nOpen it with this link (it signs this browser in):\n${running.openUrl}\n`);
  io.out(`An agent on this computer reaches the catalog at ${running.url}${CATALOG_MCP_PATH} with the header ${AUTH.headerName} and the key from that link.\n`);
  if (!running.plugin.installed) io.out(`The Nightshift plugin is not installed yet. Install it in your agent, then reload the page: ${PLUGIN_INSTALL_URL}\n`);
  if (config.openBrowser) {
    const report = (context: unknown, message: string) => { io.err(`${message}: ${describeError((context as { err?: unknown }).err)}\n`); };
    openInBrowser(running.openUrl, { info: () => undefined, warn: report, error: report }, io.platform);
  }
  io.onStopRequest(() => {
    const stopping = running.runningScheduledPrompts();
    if (stopping.length > 0) io.out(`Closing the app stops these scheduled runs: ${stopping.join(", ")}\n`);
    running.close().then(
      () => { io.exit(0); },
      (error: unknown) => {
        io.err(`stopping failed: ${describeError(error)}\n`);
        io.exit(1);
      },
    );
  });
  return 0;
};
