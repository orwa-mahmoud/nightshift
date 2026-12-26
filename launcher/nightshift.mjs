#!/usr/bin/env node
// The npm package's command. It finds the core this release ships for the computer in its optional
// platform package, installs it into the per-user store with the plugin's verified installer (the
// same store the plugin's hooks and watchman read), and starts the app with the screens from the
// UI package and this package's own plugin folder. Nothing is downloaded or compiled.
import { spawn, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const pluginRoot = join(here, "..", "plugin");
const own = JSON.parse(readFileSync(join(here, "..", "package.json"), "utf8"));
const platforms = JSON.parse(readFileSync(join(here, "platforms.json"), "utf8"));
const require = createRequire(import.meta.url);
const windows = process.platform === "win32";

/** The C library a Linux Node runs on, as npm's `libc` field names it. */
const libc = () => {
  if (process.platform !== "linux") return undefined;
  return process.report.getReport().header.glibcVersionRuntime ? "glibc" : "musl";
};

/** The folder of an installed package, or undefined when npm did not install it. */
const packageFolder = (name) => {
  try {
    return dirname(require.resolve(`${name}/package.json`));
  } catch (error) {
    if (error.code === "MODULE_NOT_FOUND") return undefined;
    throw error;
  }
};

/** The plugin's launcher for this platform, as a program and its first arguments. */
const [launcher, ...launcherArgs] = windows
  ? ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(pluginRoot, "runtime", "windows", "ns.ps1")]
  : [join(pluginRoot, "runtime", "ns")];

/** The plugin's launcher, run with `args`. */
const ns = (args, options) => spawnSync(launcher, [...launcherArgs, ...args], options);

const fail = (lines) => {
  for (const line of lines) process.stderr.write(`nightshift-agents: ${line}\n`);
  process.exit(1);
};

const library = libc();
const installed = ns(["install-core", "--check"], { stdio: "ignore" });
if (installed.error) throw installed.error;
if (installed.status !== 0) {
  // The plugin names the computer's platform, which is not this Node's when an Intel one is translated.
  const asset = ns(["install-core", "--platform"], { encoding: "utf8" }).stdout.trim();
  const platform = platforms.find((p) => p.asset === asset && (p.libc === undefined || p.libc === library));
  const shown = [process.platform, platform?.cpu ?? process.arch, library].filter(Boolean).join(" ");
  if (platform === undefined) {
    fail([
      `no Nightshift core is published for ${shown}.`,
      "Run the app from a checkout of the repository instead: npm start --prefix app",
    ]);
  }
  const name = `nightshift-core-${platform.package}`;
  const folder = packageFolder(name);
  if (folder === undefined) {
    const translated = platform.cpu !== process.arch;
    const processor = translated ? ` --cpu=${platform.cpu}` : "";
    fail([
      `npm did not install ${name}, the core for ${shown}.`,
      translated
        ? `This Node.js is built for ${process.arch}, so npm chose the packages for ${process.arch}.`
        : "npm leaves optional packages out with --omit=optional, or when a lockfile was written on another platform.",
      `Reinstall with: npm install ${own.name}@${own.version} --include=optional${processor}`,
    ]);
  }
  const core = join(folder, "bin", windows ? "ns.exe" : "ns");
  const install = ns(["install-core", "--from", core], { stdio: ["ignore", "inherit", "inherit"] });
  if (install.error) throw install.error;
  if (install.status !== 0) process.exit(install.status ?? 1);
}

const env = { ...process.env, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_APP_START_COMMAND: `npx ${own.name}` };
const screens = packageFolder("nightshift-ui");
if (screens !== undefined) env.NIGHTSHIFT_APP_UI_ROOT = join(screens, "dist");

const app = spawn(launcher, [...launcherArgs, "ui", ...process.argv.slice(2)], { stdio: "inherit", env });
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => app.kill(signal));
app.on("error", (error) => {
  throw error;
});
app.on("exit", (code, signal) => process.exit(code ?? (signal ? 1 : 0)));
