// A stand-in for an agent's CLI: it writes the arguments it was started with to the file
// NIGHTSHIFT_FAKE_AGENT_ARGS names, then reads its input until the server closes it. When
// NIGHTSHIFT_FAKE_AGENT_ENV names a file, it also writes there the variables
// NIGHTSHIFT_FAKE_AGENT_ENV_NAMES lists (comma separated) as it was started with them.
import { writeFileSync } from "node:fs";

writeFileSync(process.env.NIGHTSHIFT_FAKE_AGENT_ARGS, JSON.stringify(process.argv.slice(2)));
if (process.env.NIGHTSHIFT_FAKE_AGENT_ENV !== undefined) {
  const names = (process.env.NIGHTSHIFT_FAKE_AGENT_ENV_NAMES ?? "").split(",").filter((name) => name !== "");
  writeFileSync(process.env.NIGHTSHIFT_FAKE_AGENT_ENV, JSON.stringify(Object.fromEntries(names.map((name) => [name, process.env[name] ?? null]))));
}
process.stdin.resume();
process.stdin.on("end", () => process.exit(0));
