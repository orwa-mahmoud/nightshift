// A stand-in for an agent's CLI: it writes the arguments it was started with to the file
// NIGHTSHIFT_FAKE_AGENT_ARGS names, then reads its input until the server closes it.
import { writeFileSync } from "node:fs";

writeFileSync(process.env.NIGHTSHIFT_FAKE_AGENT_ARGS, JSON.stringify(process.argv.slice(2)));
process.stdin.resume();
process.stdin.on("end", () => process.exit(0));
