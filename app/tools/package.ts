/**
 * Builds the artifacts of each released component from the core binaries, the built screens and the
 * plugin folder:
 *
 *   node tools/package.ts --out <folder> [--core <asset>=<binary> …] [--pin] [--screens <folder>]
 *                         [--only core,plugin,app]
 *
 * `<asset>` is a platform the launcher's table names (darwin-arm64, linux-x64, windows-x64…). Each
 * component has its own version: the core's is `core/version.txt`, the plugin's is its host
 * manifests', the screens' is `app/package.json`'s. It writes:
 *
 *   core     assets/ns-<asset>[.exe], assets/SHA256SUMS, assets/contract.txt
 *            npm/nightshift-core-<platform>-<core version>.tgz for each platform of a given asset
 *   plugin   native/nightshift-<plugin version>-<asset>.tar.gz, the plugin folder with bin/ns and
 *            ui/dist, runnable as is; npm/nightshift-agents-<plugin version>.tgz
 *   app      ui/nightshift-ui-<screens version>.tar.gz and its .sha256;
 *            npm/nightshift-ui-<screens version>.tgz
 *
 * The plugin's `runtime/core-release.tsv` pins the core it runs: its version, each asset's SHA-256
 * and the contract it speaks. A given core must be the pinned one, digest for digest. `--pin` pins
 * the given cores instead, for a build of cores no release has published: the packaged plugin
 * copies carry rows written from them, and the repository's file is left as it is.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { contractDigest } from "./contract-digest.ts";
import { npm, tar } from "./programs.ts";
import { lineRange } from "./screens-line.ts";

export interface Platform {
  readonly package: string;
  readonly os: string;
  readonly cpu: string;
  readonly libc?: string;
  readonly asset: string;
}

export interface Core {
  readonly asset: string;
  readonly file: string;
  readonly name: string;
  readonly sha256: string;
}

/** What the plugin's core manifest pins. */
export interface Pin {
  readonly version: string;
  readonly source: string;
  readonly contract: string | undefined;
  readonly assets: ReadonlyMap<string, { readonly name: string; readonly sha256: string }>;
}

export const COMPONENTS = ["core", "plugin", "app"] as const;
export type Component = (typeof COMPONENTS)[number];

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export const repoRoot = resolve(appRoot, "..");
const pluginSource = join(repoRoot, "plugins", "nightshift");
const releaseFile = join("runtime", "core-release.tsv");
export const pinFile = join(pluginSource, releaseFile);
/** Where the plugin names the screens it ships with. */
export const screensPinFile = join(pluginSource, "runtime", "ui-release.tsv");
const launcherFolder = join(repoRoot, "launcher");
export const platforms = JSON.parse(readFileSync(join(launcherFolder, "platforms.json"), "utf8")) as readonly Platform[];
const app = JSON.parse(readFileSync(join(appRoot, "package.json"), "utf8")) as {
  name: string;
  version: string;
  description: string;
  license: string;
  repository: unknown;
  engines: unknown;
};

export const AGENTS_PACKAGE = "nightshift-agents";
export const UI_PACKAGE = app.name;
export const corePackage = (platform: Platform): string => `nightshift-core-${platform.package}`;
/** The file name a platform's core is published under. */
export const assetName = (asset: string): string => `ns-${asset}${asset.startsWith("windows-") ? ".exe" : ""}`;
/** The npm dist-tag that names the newest screens built for one contract. */
export const contractTag = (contract: string): string => `contract-${contract.slice(0, 16)}`;

function fail(message: string): never {
  throw new Error(`package: ${message}`);
}

export const sha256 = (file: string): string => createHash("sha256").update(readFileSync(file)).digest("hex");

/** The versions of the three components, as the checkout states them. */
export const versions = (): Record<Component, string> => ({
  core: readFileSync(join(repoRoot, "core", "version.txt"), "utf8").trim(),
  plugin: (JSON.parse(readFileSync(join(pluginSource, ".claude-plugin", "plugin.json"), "utf8")) as { version: string }).version,
  app: app.version,
});

/** The contract the checkout's core speaks and its screens are built for. */
export const checkoutContract = (): string => contractDigest(join(appRoot, "contracts"));

export const readPin = (text: string): Pin => {
  const rows = text
    .split("\n")
    .filter((line) => line.length > 0 && !line.startsWith("#"))
    .map((line) => line.split("\t"));
  const value = (kind: string): string | undefined => rows.find((row) => row[0] === kind)?.[1];
  const assets = new Map<string, { name: string; sha256: string }>();
  for (const [kind, asset, name, digest] of rows) {
    if (kind === "asset" && asset !== undefined && name !== undefined && digest !== undefined) assets.set(asset, { name, sha256: digest });
  }
  return {
    version: value("version") ?? fail(`${pinFile} names no version`),
    source: value("source") ?? fail(`${pinFile} names no source`),
    contract: value("contract"),
    assets,
  };
};

/** The manifest pinning `version`, `contract` and one asset row per core, keeping its comments and source. */
export const pinned = (manifest: string, version: string, contract: string, cores: readonly Pick<Core, "asset" | "name" | "sha256">[]): string => {
  const kept = manifest.split("\n").filter((line) => line.length > 0 && !/^(asset|version|contract)\t/.test(line));
  const source = kept.findIndex((line) => line.startsWith("source\t"));
  if (source < 0) fail(`${pinFile} names no source`);
  kept.splice(source, 0, `version\t${version}`);
  const rows = [...cores].sort((a, b) => a.asset.localeCompare(b.asset)).map((c) => `asset\t${c.asset}\t${c.name}\t${c.sha256}`);
  return [...kept, `contract\t${contract}`, ...rows].join("\n") + "\n";
};

/** The file naming the screens `version`, built for `contract` with the archive digest `digest`, keeping its comments and addresses. */
export const screensPinned = (manifest: string, version: string, contract: string, digest: string): string => {
  const kept = manifest.split("\n").filter((line) => line.length > 0 && !/^(version|contract|sha256)\t/.test(line));
  return [...kept, `version\t${version}`, `contract\t${contract}`, `sha256\t${digest}`].join("\n") + "\n";
};

const givenCores = (given: readonly string[]): Core[] => {
  const known = new Set(platforms.map((p) => p.asset));
  const seen = new Set<string>();
  return given.map((pair) => {
    const [asset, file] = pair.split("=", 2);
    if (asset === undefined || file === undefined || file.length === 0) fail(`--core takes <asset>=<binary>, got ${pair}`);
    if (!known.has(asset)) fail(`--core names ${asset}, which no platform publishes; known: ${[...known].join(", ")}`);
    if (seen.has(asset)) fail(`--core names ${asset} twice`);
    seen.add(asset);
    if (!existsSync(file) || !statSync(file).isFile()) fail(`--core ${asset}: no file at ${file}`);
    return { asset, file: resolve(file), name: assetName(asset), sha256: sha256(file) };
  });
};

/** A copy of the plugin folder at `target`, with no build output, carrying `manifest` as its core pin. */
const plugin = (target: string, manifest: string): void => {
  cpSync(pluginSource, target, { recursive: true, filter: (source) => !["bin", "ui"].includes(basename(source)) || dirname(source) !== pluginSource });
  writeFileSync(join(target, releaseFile), manifest);
};

const executable = (source: string, target: string): void => {
  mkdirSync(dirname(target), { recursive: true });
  cpSync(source, target);
  chmodSync(target, 0o755);
};

const writeJson = (file: string, value: unknown): void => {
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
};

/** A gzipped tar of `name` inside `folder`, with no extended attributes: an archive written on macOS otherwise carries headers other tars warn about. */
const archive = (file: string, folder: string, name: string): void => {
  execFileSync(tar, ["--no-xattrs", "-czf", file, "-C", folder, name], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
};

/** The npm tarball of `folder`, written to `destination`; the staged folder is removed. */
const pack = (folder: string, destination: string): void => {
  const [program, args] = npm(["pack", "--silent", "--pack-destination", destination]);
  execFileSync(program, args, { cwd: folder, stdio: ["ignore", "ignore", "inherit"] });
  rmSync(folder, { recursive: true });
};

const builtScreens = (folder: string): { version: string; contract: string } => {
  if (!existsSync(join(folder, "index.html"))) fail(`no built screens at ${folder}; run npm run build first`);
  if (!existsSync(join(folder, "manifest.json"))) fail(`the screens at ${folder} carry no manifest.json`);
  return JSON.parse(readFileSync(join(folder, "manifest.json"), "utf8")) as { version: string; contract: string };
};

const packageCore = (out: string, cores: readonly Core[], version: string): void => {
  const assets = join(out, "assets");
  const npm = join(out, "npm");
  for (const core of cores) executable(core.file, join(assets, core.name));
  writeFileSync(join(assets, "SHA256SUMS"), cores.map((c) => `${c.sha256}  ${c.name}\n`).join(""));
  writeFileSync(join(assets, "contract.txt"), `${checkoutContract()}\n`);
  for (const platform of platforms) {
    const core = cores.find((c) => c.asset === platform.asset);
    if (core === undefined) continue;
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
};

const packagePlugin = (out: string, cores: readonly Core[], manifest: string, screens: string, version: string): void => {
  const pin = readPin(manifest);
  const built = builtScreens(screens);
  if (pin.contract !== undefined && built.contract !== pin.contract) {
    fail(`the screens at ${screens} (version ${built.version}) are built for contract ${built.contract}, and the pinned core ${pin.version} speaks ${pin.contract}; give --screens a build that fits it`);
  }
  const native = join(out, "native");
  const npm = join(out, "npm");
  for (const core of cores) {
    const stage = join(native, `nightshift-${version}-${core.asset}`);
    const root = join(stage, "nightshift");
    plugin(root, manifest);
    executable(core.file, join(root, "bin", core.asset.startsWith("windows-") ? "ns.exe" : "ns"));
    cpSync(screens, join(root, "ui", "dist"), { recursive: true });
    archive(`${stage}.tar.gz`, stage, "nightshift");
    rmSync(stage, { recursive: true });
  }
  const agents = join(npm, AGENTS_PACKAGE);
  plugin(join(agents, "plugin"), manifest);
  cpSync(join(launcherFolder, "nightshift.mjs"), join(agents, "bin", "nightshift.mjs"));
  chmodSync(join(agents, "bin", "nightshift.mjs"), 0o755);
  cpSync(join(launcherFolder, "platforms.json"), join(agents, "bin", "platforms.json"));
  writeJson(join(agents, "package.json"), {
    name: AGENTS_PACKAGE,
    version,
    description: app.description,
    license: app.license,
    repository: app.repository,
    type: "module",
    bin: { [AGENTS_PACKAGE]: "bin/nightshift.mjs" },
    scripts: { start: "node bin/nightshift.mjs" },
    files: ["bin", "plugin"],
    engines: app.engines,
    // A range and not a dist-tag: npm keeps the version its lockfile holds for a tag, even after the
    // tag moved, and an update would run the new core with the old screens.
    dependencies: { [UI_PACKAGE]: lineRange(built.version) },
    optionalDependencies: Object.fromEntries(platforms.map((p) => [corePackage(p), pin.version])),
  });
  pack(agents, npm);
};

const packageApp = (out: string, screens: string): void => {
  const built = builtScreens(screens);
  if (built.version !== app.version) fail(`the screens at ${screens} are version ${built.version}, and app/package.json says ${app.version}; run npm run build`);
  const ui = join(out, "ui");
  const stage = join(ui, "stage");
  cpSync(screens, join(stage, "nightshift-ui"), { recursive: true });
  const file = join(ui, `nightshift-ui-${app.version}.tar.gz`);
  archive(file, stage, "nightshift-ui");
  rmSync(stage, { recursive: true });
  writeFileSync(`${file}.sha256`, `${sha256(file)}  ${basename(file)}\n`);
  const npm = join(out, "npm");
  const folder = join(npm, UI_PACKAGE);
  cpSync(screens, join(folder, "dist"), { recursive: true });
  writeJson(join(folder, "package.json"), {
    name: UI_PACKAGE,
    version: app.version,
    description: "The screens of the Nightshift app, served by the Nightshift core.",
    license: app.license,
    repository: app.repository,
    files: ["dist"],
  });
  pack(folder, npm);
  // The dist-tags the screens are published under, for a registry served from this folder.
  writeJson(join(npm, "dist-tags.json"), { [UI_PACKAGE]: { [contractTag(built.contract)]: app.version, latest: app.version } });
};

export interface PackageOptions {
  readonly out: string;
  readonly cores: readonly string[];
  readonly pin: boolean;
  /** The plugin's core manifest to ship in place of the checkout's. */
  readonly manifest?: string;
  readonly screens: string;
  readonly only: readonly Component[];
}

/** Package `only` into `out`, and answer the plugin's core manifest the packages carry. */
export const packageRelease = (options: PackageOptions): string => {
  const out = resolve(options.out);
  const cores = givenCores(options.cores);
  const version = versions();
  const repository = options.manifest ?? readFileSync(pinFile, "utf8");
  const manifest = options.pin ? pinned(repository, version.core, checkoutContract(), cores) : repository;
  const pin = readPin(manifest);
  // The plugin ships the cores it pins, digest for digest; a core release packages new ones.
  for (const core of options.only.includes("plugin") ? cores : []) {
    const row = pin.assets.get(core.asset);
    if (row === undefined) fail(`the plugin pins no ${core.asset} core for ${pin.version}; pin a released core, or pass --pin for a build no release published`);
    if (row.sha256 !== core.sha256) fail(`${core.file} is not the ${core.asset} core the plugin pins for ${pin.version}: its SHA-256 is ${core.sha256}, the pin is ${row.sha256}`);
  }
  rmSync(out, { recursive: true, force: true });
  for (const folder of ["assets", "native", "npm", "ui"]) mkdirSync(join(out, folder), { recursive: true });
  const needsCores = options.only.filter((c) => c !== "app");
  if (needsCores.length > 0 && cores.length === 0) fail(`--core names at least one core for ${needsCores.join(" and ")}: --core <asset>=<binary>`);
  if (options.only.includes("core")) packageCore(out, cores, version.core);
  if (options.only.includes("plugin")) packagePlugin(out, cores, manifest, resolve(options.screens), version.plugin);
  if (options.only.includes("app")) packageApp(out, resolve(options.screens));
  return manifest;
};

const main = (): void => {
  const { values } = parseArgs({
    options: {
      out: { type: "string" },
      core: { type: "string", multiple: true },
      pin: { type: "boolean", default: false },
      screens: { type: "string", default: join(appRoot, "dist", "ui") },
      only: { type: "string", default: COMPONENTS.join(",") },
    },
    strict: true,
  });
  const only = values.only.split(",").map((name) => (COMPONENTS as readonly string[]).includes(name) ? (name as Component) : fail(`--only names ${name}; known: ${COMPONENTS.join(", ")}`));
  packageRelease({ out: values.out ?? fail("--out names the folder to write"), cores: values.core ?? [], pin: values.pin, screens: values.screens, only });
  const version = versions();
  const packaged = only.map((c) => `${c} ${version[c]}`).join(", ");
  process.stdout.write(`packaged ${packaged} in ${resolve(values.out ?? "")}\n`);
};

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
    process.exit(1);
  }
}
