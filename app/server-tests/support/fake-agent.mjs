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

// With NIGHTSHIFT_FAKE_AGENT_SCRIPT naming a JSON file, the stand-in also answers: the file holds
// one list of steps for each message it is sent, in order, counted across restarts and across
// stand-ins at work together by one file beside the script for each turn taken. A step is a line to print as the agent would, or one of two directions:
// {"fake":"wait","file":PATH} holds the turn until that file exists, and {"fake":"exit","code":N}
// ends the process there, in the middle of the turn. Every message it is sent is also written,
// as it arrived, to a file beside the script named `<script>.received`.
const script = process.env.NIGHTSHIFT_FAKE_AGENT_SCRIPT;
if (script !== undefined) {
  const { appendFileSync, closeSync, existsSync, openSync, readFileSync } = await import("node:fs");
  const turns = JSON.parse(readFileSync(script, "utf8"));
  // Takes the next turn nobody has: only one stand-in can create a turn's file.
  const nextTurn = () => {
    for (let turn = 0; ; turn += 1) {
      try {
        closeSync(openSync(`${script}.turn-${turn}`, "wx"));
        return turn;
      } catch (error) {
        if (error.code !== "EEXIST") throw error;
      }
    }
  };
  const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  let queue = Promise.resolve();
  const play = async () => {
    for (const step of turns[nextTurn()] ?? []) {
      if (step.fake === "wait") {
        while (!existsSync(step.file)) await pause(10);
      } else if (step.fake === "exit") {
        process.exit(step.code);
      } else {
        process.stdout.write(`${JSON.stringify(step)}\n`);
      }
    }
  };
  let buffered = "";
  process.stdin.setEncoding("utf8").on("data", (chunk) => {
    buffered += chunk;
    const lines = buffered.split("\n");
    buffered = lines.pop() ?? "";
    for (const line of lines) {
      if (line.trim() === "") continue;
      // What the agent was handed, as it arrived, for a test to read back.
      appendFileSync(`${script}.received`, `${line}\n`);
      queue = queue.then(play);
    }
  });
}
