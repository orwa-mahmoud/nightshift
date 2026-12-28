#!/usr/bin/env node
// One workspace worked through both channels of a release: the plugin's own launcher (a native
// install) and the app (the npm package, or the same native install's `ns ui`).
//
//   node cross-channel.mjs --plugin-ns <native install>/runtime/ns --app <program that starts the app>
//
// A run the plugin creates is read, messaged and stopped from the app; a run the app creates is
// read, messaged and stopped by the plugin; a workspace whose state a newer release wrote stays
// readable from both while neither writes to it; and the app tells a plugin an agent installed
// from its own core. Needs git and Node, and HOME set to a folder of
// its own. Exit 0 when every check holds; the first failed check is printed and exits 1.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({ options: { "plugin-ns": { type: "string" }, app: { type: "string" } }, strict: true });
const pluginNs = values["plugin-ns"];
const appCommand = values.app;
if (pluginNs === undefined || appCommand === undefined) {
  process.stderr.write("usage: cross-channel.mjs --plugin-ns <path> --app <program>\n");
  process.exit(2);
}
const home = process.env.HOME;
const KEY_HEADER = "x-nightshift-key";
/** How long the app's output is quiet before its start lines count as all printed. */
const START_LINES_QUIET_MS = 500;

let checks = 0;
const check = (what, holds, detail = "") => {
  if (!holds) {
    process.stderr.write(`not ok: ${what}${detail === "" ? "" : `\n${detail}`}\n`);
    process.exit(1);
  }
  checks += 1;
  process.stdout.write(`ok ${checks} ${what}\n`);
};

/** The plugin's launcher, run in `project`; its status and everything it printed. */
const ns = (project, args, input) => {
  const done = spawnSync(pluginNs, args, { cwd: project, encoding: "utf8", input, env: { ...process.env, NIGHTSHIFT_WORKSPACE: "", NIGHTSHIFT_SHIFT: "" } });
  if (done.error) throw done.error;
  return { status: done.status, text: `${done.stdout}${done.stderr}` };
};

const git = (project, ...args) => execFileSync("git", args, { cwd: project, stdio: ["ignore", "pipe", "pipe"], encoding: "utf8" });

/** A Git project at `path` with Nightshift set up and one commit. */
const project = (path) => {
  mkdirSync(path, { recursive: true });
  git(path, "init", "--quiet", "--initial-branch", "main");
  git(path, "config", "user.name", "Night Owl");
  git(path, "config", "user.email", "owl@example.invalid");
  writeFileSync(join(path, "README.md"), "# Harbor\n");
  git(path, "add", "README.md");
  git(path, "commit", "--quiet", "--message", "chore: start");
  const made = ns(path, ["scaffold", "--project", path]);
  check(`the plugin sets up ${path}`, made.status === 0, made.text);
};

/** A staged plan `name` with one open item, written by the plugin. */
const plan = (path, name) => {
  const made = ns(path, ["plan-new", "--project", path, "--name", name]);
  const wrote = /^wrote (.+)$/m.exec(made.text)?.[1];
  check(`the plugin writes the plan ${name}`, made.status === 0 && wrote !== undefined, made.text);
  const items = join(path, dirname(wrote), "items");
  mkdirSync(items, { recursive: true });
  writeFileSync(join(items, "01-say-hello.md"), "# 1. Say hello.\n\n- [ ] Done\n\n- Verify: the greeting is printed.\n- Commit: `feat: say hello`\n");
};

/** The app, started on a free port; resolves once it prints its link. */
const startApp = () =>
  new Promise((resolve, reject) => {
    const child = spawn(appCommand, ["--no-open", "--port", "0"], { stdio: ["ignore", "pipe", "pipe"], detached: true });
    let printed = "";
    let logged = "";
    let settled;
    const timer = setTimeout(() => reject(new Error(`the app printed no link in 60 s:\n${printed}\n${logged}`)), 60_000);
    child.stderr.on("data", (chunk) => (logged += chunk));
    child.stdout.on("data", (chunk) => {
      printed += chunk;
      const url = /^Nightshift is running at (http:\/\/\S+)$/m.exec(printed);
      const key = new RegExp(`with the header ${KEY_HEADER}: (\\S+)$`, "m").exec(printed);
      if (url === null || key === null || !/^Core /m.test(printed)) return;
      // The start lines arrive in several writes: the app is ready once they stop coming.
      clearTimeout(settled);
      settled = setTimeout(() => {
        clearTimeout(timer);
        resolve({
          url: url[1],
          key: key[1],
          printed: () => printed,
          close: () =>
            new Promise((done) => {
              child.once("exit", done);
              process.kill(-child.pid, "SIGTERM");
            }),
        });
      }, START_LINES_QUIET_MS);
    });
    child.once("exit", (code) => reject(new Error(`the app exited with ${code}:\n${printed}\n${logged}`)));
  });

const api = async (app, method, path, body) => {
  const response = await fetch(`${app.url}${path}`, {
    method,
    headers: { [KEY_HEADER]: app.key, "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  return { status: response.status, text, json: text.startsWith("{") || text.startsWith("[") ? JSON.parse(text) : undefined };
};

const projectId = async (app, path) => {
  const listed = await api(app, "GET", "/api/projects");
  const found = listed.json?.projects.find((p) => p.path === path);
  check(`the app lists the project ${path}`, found !== undefined, listed.text);
  return found.id;
};

const runFolder = (path, run) => join(path, ".nightshift", "shifts", run);
const runsOf = (path) => (existsSync(join(path, ".nightshift", "shifts")) ? readdirSync(join(path, ".nightshift", "shifts")).sort() : []);

const work = join(home, "work");
const harbor = join(work, "harbor");
project(harbor);

// A run the plugin creates, steered from the app.
plan(harbor, "greeting");
const started = ns(harbor, ["start-shift", "--project", harbor, "--plan", "greeting", "--host", "claude"]);
const pluginRun = /^ok shift (\S+)/m.exec(started.text)?.[1];
check("the plugin starts the plan as a run", started.status === 0 && pluginRun !== undefined, started.text);

let app = await startApp();
check("the app runs the release's core", /^Core \d+\.\d+\.\d+ at /m.test(app.printed()), app.printed());
check("the app says no agent has the plugin, and what that leaves out", /No agent has the Nightshift plugin installed.*unattended/.test(app.printed()), app.printed());
check("the app serves its screens", !app.printed().includes("screens are not installed") && (await fetch(app.url)).status === 200, app.printed());
const id = await projectId(app, harbor);
const listed = await api(app, "GET", `/api/projects/${id}/shifts`);
check("the app lists the plugin's run under the same id", listed.json?.shifts.some((r) => r.id === pluginRun), listed.text);
const detail = await api(app, "GET", `/api/projects/${id}/shifts/${pluginRun}`);
check("the app opens the plugin's run with its item", detail.status === 200 && detail.text.includes("Say hello"), detail.text);

const sent = await api(app, "POST", `/api/projects/${id}/shifts/${pluginRun}/messages`, { text: "Use a warm greeting." });
check("the app sends the run a message", sent.status < 300, sent.text);
const messages = join(runFolder(harbor, pluginRun), "inbox", "messages.md");
check("the message is in the run's own records", existsSync(messages) && readFileSync(messages, "utf8").includes("Use a warm greeting."));

const stopped = await api(app, "POST", `/api/projects/${id}/shifts/${pluginRun}/stop`, { reason: "enough for tonight" });
check("the app stops the plugin's run", stopped.status < 300, stopped.text);
const status = ns(harbor, ["status", "--project", harbor, "--shift", pluginRun]);
check("the plugin reads the app's stop-work order", status.status === 0 && /stop/i.test(status.text) && existsSync(join(runFolder(harbor, pluginRun), "STOP")), status.text);

// A run the app creates, steered by the plugin.
plan(harbor, "farewell");
const before = runsOf(harbor);
const created = await api(app, "POST", `/api/projects/${id}/shifts`, { plan: "farewell", host: "claude" });
const appRun = runsOf(harbor).find((r) => !before.includes(r));
check("the app starts a plan as a run", created.status < 300 && appRun !== undefined, created.text);
check("the app answers with the run's id on disk", created.text.includes(appRun), created.text);
const seen = ns(harbor, ["status", "--project", harbor, "--shift", appRun]);
check("the plugin reads the app's run", seen.status === 0 && seen.text.includes("Say hello"), seen.text);
const told = ns(harbor, ["send-message", "--project", harbor, "--shift", appRun, "--text", "Keep it short."]);
check("the plugin sends the app's run a message", told.status === 0, told.text);
const halted = ns(harbor, ["stop-shift", "--project", harbor, "--shift", appRun, "--reason", "done"]);
check("the plugin stops the app's run", halted.status === 0, halted.text);
const after = await api(app, "GET", `/api/projects/${id}/shifts/${appRun}`);
check("the app shows the plugin's stop on its own run", after.status === 200 && existsSync(join(runFolder(harbor, appRun), "STOP")), after.text);

// State a newer release wrote: readable from both channels, written by neither.
plan(harbor, "later");
const marker = join(harbor, ".nightshift", "state-version");
const current = readFileSync(marker, "utf8");
writeFileSync(marker, `${Number(current.trim()) + 1}\n`);
const plans = join(harbor, ".nightshift", "plans");
const snapshot = () => JSON.stringify([runsOf(harbor), readdirSync(plans).sort(), readFileSync(messages, "utf8")]);
const untouched = snapshot();
const refusedPlan = ns(harbor, ["plan-new", "--project", harbor, "--name", "much later"]);
check("the plugin refuses to write a plan on newer state", refusedPlan.status !== 0 && /newer/i.test(refusedPlan.text), refusedPlan.text);
const refusedStart = ns(harbor, ["start-shift", "--project", harbor, "--plan", "later", "--host", "claude"]);
check("the plugin refuses to start a run on newer state, and says to upgrade", refusedStart.status !== 0 && /newer/i.test(refusedStart.text) && /upgrade/i.test(refusedStart.text), refusedStart.text);
const appRefused = await api(app, "POST", `/api/projects/${id}/shifts`, { plan: "later", host: "claude" });
check("the app refuses to start a run on newer state", appRefused.status >= 400, appRefused.text);
const stillListed = await api(app, "GET", `/api/projects/${id}/shifts`);
check("the app still lists the runs of newer state", stillListed.status === 200 && stillListed.json.shifts.some((r) => r.id === pluginRun), stillListed.text);
check("newer state is left as it was", snapshot() === untouched && readFileSync(marker, "utf8") === `${Number(current.trim()) + 1}\n`);
writeFileSync(marker, current);

await app.close();
// The app restarted, as after an update of its screens or its package, now beside a copy of the
// plugin an agent installed: the runs are where they were, and the app stops asking for the plugin.
cpSync(dirname(dirname(pluginNs)), join(home, ".gemini", "config", "plugins", "nightshift"), { recursive: true });
app = await startApp();
check("the app sees the plugin an agent installed", !app.printed().includes("No agent has the Nightshift plugin installed"), app.printed());
const again = await api(app, "GET", `/api/projects/${await projectId(app, harbor)}/shifts`);
check("a restarted app shows both runs", [pluginRun, appRun].every((run) => again.json?.shifts.some((r) => r.id === run)), again.text);
await app.close();
process.stdout.write(`cross-channel: ${checks} checks passed\n`);
