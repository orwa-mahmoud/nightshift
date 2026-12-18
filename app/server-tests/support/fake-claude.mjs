// A Claude Code that answers the probes with known text and, asked to hold a conversation, records
// what it was started with. Its model list is asked without keeping a session; a conversation is not.

/** What Claude Code answers an initialize request with: the models the account may pick, aliases first. */
const INITIALIZE_ANSWER = {
  type: "control_response",
  response: {
    subtype: "success",
    response: {
      models: [
        { value: "default", resolvedModel: "claude-opus-9" },
        { value: "opus", resolvedModel: "claude-opus-9", displayName: "Opus 9", supportedEffortLevels: ["low", "high"] },
        { value: "fable[1m]", resolvedModel: "claude-fable-9" },
      ],
      account: { apiProvider: "firstParty" },
    },
  },
};

const args = process.argv.slice(2);
if (args[0] === "--version") console.log("2.1.3 (Claude Code)");
else if (args[0] === "auth") console.log('{"loggedIn": true}');
else if (args[0] === "-p" && args.includes("--no-session-persistence")) process.stdin.once("data", () => { console.log(JSON.stringify(INITIALIZE_ANSWER)); });
else if (args[0] === "-p") await import("./fake-agent.mjs");
