/**
 * Builds every artifact of a release from the core binaries, the built screens and the plugin folder:
 *
 *   node tools/package.ts --out <folder> --core <asset>=<binary> [--core …] [--screens <folder>]
 *
 * `<asset>` is a platform the plugin's core manifest names (darwin-arm64, linux-x64, windows-x64…).
 * The release version is the one `plugins/nightshift/runtime/core-release.tsv` names, and the screens'
 * version is this package's. It writes:
 *
 *   assets/ns-<asset>[.exe]                 the release assets the plugin's installer downloads
 *   native/nightshift-<version>-<asset>.tar.gz   the plugin folder with bin/ns and ui/dist, runnable as is
 *   npm/*.tgz                               nightshift-ui, one nightshift-core-<platform> per platform
 *                                           whose asset was given, and the nightshift-agents package
 *
 * Every copy of the plugin pins the SHA-256 of each given asset in its core manifest.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

interface Platform {
  readonly package: string;
  readonly os: string;
  readonly cpu: string;
  readonly libc?: string;
  readonly asset: string;
}

interface Core {
  readonly asset: string;
  readonly file: string;
  readonly name: string;
  readonly sha256: string;
}

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const pluginSource = resolve(appRoot, "..", "plugins", "nightshift");
const releaseFile = join("runtime", "core-release.tsv");
const launcherFolder = join(appRoot, "launcher");
const platforms = JSON.parse(readFileSync(join(launcherFolder, "platforms.json"), "utf8")) as readonly Platform[];
const app = JSON.parse(readFileSync(join(appRoot, "package.json"), "utf8")) as {
  name: string;
  version: string;
  description: string;
  license: string;
  repository: unknown;
  engines: unknown;
};
const corePackage = (platform: Platform): string => `nightshift-core-${platform.package}`;
const uiPackage = "nightshift-ui";

function fail(message: string): never {
  throw new Error(`package: ${message}`);
}

const sha256 = (file: string): string => createHash("sha256").update(readFileSync(file)).digest("hex");

/** The core manifest's version row. */
const releaseVersion = (manifest: string): string => {
  const row = manifest.split("\n").find((line) => line.startsWith("version\t"));
  return row?.split("\t")[1] ?? fail(`${join(pluginSource, releaseFile)} names no version`);
};

/** The manifest with one asset row per given core, replacing the rows it had. */
const pinned = (manifest: string, cores: readonly Core[]): string => {
  const kept = manifest.split("\n").filter((line) => line.length > 0 && !line.startsWith("asset\t"));
  return [...kept, ...cores.map((c) => `asset\t${c.asset}\t${c.name}\t${c.sha256}`)].join("\n") + "\n";
};

const cores = (given: readonly string[]): Core[] => {
  const known = new Set(platforms.map((p) => p.asset));
  const seen = new Set<string>();
  return given.map((pair) => {
    const [asset, file] = pair.split("=", 2);
    if (asset === undefined || file === undefined || file.length === 0) fail(`--core takes <asset>=<binary>, got ${pair}`);
    if (!known.has(asset)) fail(`--core names ${asset}, which no platform publishes; known: ${[...known].join(", ")}`);
    if (seen.has(asset)) fail(`--core names ${asset} twice`);
    seen.add(asset);
    if (!existsSync(file) || !statSync(file).isFile()) fail(`--core ${asset}: no file at ${file}`);
    const name = `ns-${asset}${asset.startsWith("windows-") ? ".exe" : ""}`;
    return { asset, file: resolve(file), name, sha256: sha256(file) };
  });
};

/** A copy of the plugin folder at `target`, with no build output, pinning `cores`. */
const plugin = (target: string, manifest: string, given: readonly Core[]): void => {
  cpSync(pluginSource, target, { recursive: true, filter: (source) => !["bin", "ui"].includes(basename(source)) || dirname(source) !== pluginSource });
  writeFileSync(join(target, releaseFile), pinned(manifest, given));
};

const executable = (source: string, target: string): void => {
  mkdirSync(dirname(target), { recursive: true });
  cpSync(source, target);
  chmodSync(target, 0o755);
};

const writeJson = (file: string, value: unknown): void => {
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
};

/** The npm tarball of `folder`, written to `destination`; the staged folder is removed. */
const pack = (folder: string, destination: string): void => {
  execFileSync("npm", ["pack", "--silent", "--pack-destination", destination], { cwd: folder, stdio: ["ignore", "ignore", "inherit"] });
  rmSync(folder, { recursive: true });
};

const main = (): void => {
  const { values } = parseArgs({
    options: {
      out: { type: "string" },
      core: { type: "string", multiple: true },
      screens: { type: "string", default: join(appRoot, "dist", "ui") },
    },
    strict: true,
  });
  const out = resolve(values.out ?? fail("--out names the folder to write"));
  const screens = resolve(values.screens);
  if (!existsSync(join(screens, "index.html"))) fail(`no built screens at ${screens}; run npm run build first`);
  if (!existsSync(join(screens, "manifest.json"))) fail(`the screens at ${screens} carry no manifest.json`);
  const given = cores(values.core ?? fail("--core names at least one core: --core <asset>=<binary>"));
  const manifest = readFileSync(join(pluginSource, releaseFile), "utf8");
  const version = releaseVersion(manifest);
  rmSync(out, { recursive: true, force: true });
  const assets = join(out, "assets");
  const native = join(out, "native");
  const npm = join(out, "npm");
  for (const folder of [assets, native, npm]) mkdirSync(folder, { recursive: true });

  for (const core of given) {
    executable(core.file, join(assets, core.name));
    const stage = join(native, `nightshift-${version}-${core.asset}`);
    const root = join(stage, "nightshift");
    plugin(root, manifest, given);
    executable(core.file, join(root, "bin", core.asset.startsWith("windows-") ? "ns.exe" : "ns"));
    cpSync(screens, join(root, "ui", "dist"), { recursive: true });
    // No extended attributes: an archive written on macOS otherwise carries headers other tars warn about.
    execFileSync("tar", ["--no-xattrs", "-czf", `${stage}.tar.gz`, "-C", stage, "nightshift"], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
    rmSync(stage, { recursive: true });
  }

  const ui = join(npm, uiPackage);
  cpSync(screens, join(ui, "dist"), { recursive: true });
  writeJson(join(ui, "package.json"), {
    name: uiPackage,
    version: app.version,
    description: "The screens of the Nightshift app, served by the Nightshift core.",
    license: app.license,
    repository: app.repository,
    files: ["dist"],
  });
  pack(ui, npm);

  const packaged = platforms.filter((p) => given.some((c) => c.asset === p.asset));
  for (const platform of packaged) {
    const core = given.find((c) => c.asset === platform.asset) ?? fail(`no core for ${platform.asset}`);
    const folder = join(npm, corePackage(platform));
    executable(core.file, join(folder, "bin", platform.os === "win32" ? "ns.exe" : "ns"));
    writeJson(join(folder, "package.json"), {
      name: corePackage(platform),
      version,
      description: `The Nightshift core for ${[platform.os, platform.cpu, platform.libc].filter(Boolean).join(" ")}.`,
      license: app.license,
      repository: app.repository,
      os: [platform.os],
      cpu: [platform.cpu],
      ...(platform.libc === undefined ? {} : { libc: [platform.libc] }),
      files: ["bin"],
    });
    pack(folder, npm);
  }

  const agents = join(npm, app.name);
  plugin(join(agents, "plugin"), manifest, given);
  cpSync(join(launcherFolder, "nightshift.mjs"), join(agents, "bin", "nightshift.mjs"));
  chmodSync(join(agents, "bin", "nightshift.mjs"), 0o755);
  cpSync(join(launcherFolder, "platforms.json"), join(agents, "bin", "platforms.json"));
  writeJson(join(agents, "package.json"), {
    name: app.name,
    version,
    description: app.description,
    license: app.license,
    repository: app.repository,
    type: "module",
    bin: { [app.name]: "bin/nightshift.mjs" },
    files: ["bin", "plugin"],
    engines: app.engines,
    dependencies: { [uiPackage]: `^${app.version}` },
    optionalDependencies: Object.fromEntries(platforms.map((p) => [corePackage(p), version])),
  });
  pack(agents, npm);
  process.stdout.write(`packaged ${version} for ${given.map((c) => c.asset).join(", ")} in ${out}\n`);
};

main();
