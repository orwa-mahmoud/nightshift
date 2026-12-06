#!/usr/bin/env node
import { describeError, runCli } from "./cli.js";

try {
  process.exitCode = await runCli({
    args: process.argv.slice(2),
    env: process.env,
    platform: process.platform,
    out: (text) => process.stdout.write(text),
    err: (text) => process.stderr.write(text),
    onStopRequest: (stop) => {
      process.once("SIGINT", stop);
      process.once("SIGTERM", stop);
    },
    exit: (code) => process.exit(code),
  });
} catch (error: unknown) {
  process.stderr.write(`Nightshift could not start: ${describeError(error)}\n`);
  process.exitCode = 1;
}
