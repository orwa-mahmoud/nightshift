/**
 * Publishes one released component, or says what it would publish:
 *
 *   node tools/release.ts core   --binaries <folder> --remote <remote> [--targets a,b] [--publish]
 *   node tools/release.ts plugin --remote <remote> [--targets a,b] [--pin-file <file>] [--publish]
 *   node tools/release.ts app    --remote <remote> [--publish]
 *
 * `<remote>` is `github` (GitHub releases through `gh`, npm through `npm`) or `folder:<path>`, a
 * folder that stands for both: `releases/<tag>/<asset>`, `npm/<package>-<version>.tgz` with
 * `npm/dist-tags.json`, and `pulls/<branch>/`. Without `--publish` nothing is written anywhere:
 * each step prints what it would do against what the remote already holds.
 *
 *   core     `--binaries` holds one `ns-<asset>[.exe]` per target, built once. The release assets,
 *            their SHA256SUMS and the npm platform packages are made from those same files. Once
 *            every one is published and read back with the same digest, a pull request moves the
 *            plugin's pin (`plugins/nightshift/runtime/core-release.tsv`) to this core. The release
 *            workflow merges it and releases the plugin (`.github/ship-plugin.sh`).
 *   plugin   The pinned cores (`--pin-file` names a pin other than the checkout's, such as one a
 *            pull request proposes) are fetched from their release and checked against the pin, the
 *            newest screens published for the pinned contract are fetched and checked, and the
 *            native archives and `nightshift-agents` are published from them.
 *   app      The built screens are published as a release archive with its checksum and as
 *            `nightshift-ui`, tagged for the contract they were built for. Screens for another
 *            contract than the last ones published are refused in the same minor line, since
 *            `nightshift-agents` takes any version of its line. Once the archive is
 *            read back with its digest, a pull request names it in the plugin
 *            (`plugins/nightshift/runtime/ui-release.tsv`), as a change that releases nothing by
 *            itself: the next plugin release carries it.
 *
 * Every step can run again after a failure: what is already published with the same content is
 * left as it is, and a published file with other content stops the release, since nothing that was
 * published is ever replaced.
 */
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  AGENTS_PACKAGE,
  UI_PACKAGE,
  assetName,
  checkoutContract,
  contractTag,
  corePackage,
  packageRelease,
  pinFile,
  pinned,
  platforms,
  readPin,
  repoRoot,
  screensPinFile,
  screensPinned,
  sha256,
  versions,
} from "./package.ts";
import { byCodeUnit } from "./order.ts";
import { npm, tar } from "./programs.ts";
import { lineProblem, type Screens } from "./screens-line.ts";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PIN_PATH = relative(repoRoot, pinFile).replaceAll("\\", "/");
const SCREENS_PIN_PATH = relative(repoRoot, screensPinFile).replaceAll("\\", "/");

function fail(message: string): never {
  throw new Error(`release: ${message}`);
}

const say = (line: string): void => {
  process.stdout.write(`${line}\n`);
};

/** Where a release is published. Reads never change it. */
interface Remote {
  readonly name: string;
  /** How often a package just published is looked for, and the seconds between looks. */
  readonly settles: { readonly looks: number; readonly seconds: number };
  /** Add a file to a release that is still a draft; a published one takes no more files. */
  uploadAsset(tag: string, file: string): void;
  isPublished(tag: string): boolean;
  /** Publish the draft release `tag` names, with the files it holds. */
  publishRelease(tag: string): void;
  /** Fetch a release's asset to `to`; false when it is not there. */
  downloadAsset(tag: string, name: string, to: string): boolean;
  /** Fetch a published package's tarball to `to`; false when that version is not published. */
  downloadPackage(name: string, version: string, to: string): boolean;
  publishPackage(tarball: string, name: string, version: string, tags: readonly string[]): void;
  /** The version a package's dist-tag names. */
  taggedVersion(name: string, tag: string): string | undefined;
  /** Open, or update, a pull request from `branch` that sets `path` to `content`. */
  proposeFile(branch: string, title: string, body: string, path: string, content: string): void;
}

const run = (program: string, args: readonly string[], cwd?: string): string => execFileSync(program, args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });

const attempt = (program: string, args: readonly string[], cwd?: string): string | undefined => {
  try {
    return run(program, args, cwd);
  } catch {
    return undefined;
  }
};

/** A folder standing for GitHub's releases, the npm registry and pull requests. */
const folderRemote = (root: string): Remote => {
  const tagsFile = join(root, "npm", "dist-tags.json");
  const tags = (): Record<string, Record<string, string>> => (existsSync(tagsFile) ? (JSON.parse(readFileSync(tagsFile, "utf8")) as Record<string, Record<string, string>>) : {});
  const publishedFile = join(root, "releases", "published.json");
  const publishedTags = (): string[] => (existsSync(publishedFile) ? (JSON.parse(readFileSync(publishedFile, "utf8")) as string[]) : []);
  // A dry run of an interrupted release: the remote refuses every write after this many.
  let writesLeft = Number(process.env.NIGHTSHIFT_RELEASE_FOLDER_WRITES ?? Number.POSITIVE_INFINITY);
  const write = (what: string): void => {
    if (writesLeft <= 0) fail(`the folder remote refused to write ${what}: NIGHTSHIFT_RELEASE_FOLDER_WRITES is used up`);
    writesLeft -= 1;
  };
  // A dry run of a registry that shows a package some looks after it took it.
  const hidden = new Map<string, number>();
  const lag = Number(process.env.NIGHTSHIFT_RELEASE_FOLDER_LAG ?? 0);
  return {
    name: `folder ${root}`,
    settles: { looks: 3, seconds: 0 },
    uploadAsset: (tag, file) => {
      if (publishedTags().includes(tag)) fail(`the release ${tag} is published and takes no ${basename(file)}`);
      write(`${tag}/${basename(file)}`);
      mkdirSync(join(root, "releases", tag), { recursive: true });
      cpSync(file, join(root, "releases", tag, basename(file)));
    },
    isPublished: (tag) => publishedTags().includes(tag),
    publishRelease: (tag) => {
      write(`the release ${tag}`);
      writeFileSync(publishedFile, `${JSON.stringify([...publishedTags(), tag])}\n`);
    },
    downloadAsset: (tag, name, to) => {
      const file = join(root, "releases", tag, name);
      if (!existsSync(file)) return false;
      cpSync(file, to);
      return true;
    },
    downloadPackage: (name, version, to) => {
      const file = join(root, "npm", `${name}-${version}.tgz`);
      const looks = hidden.get(file) ?? 0;
      if (looks > 0) hidden.set(file, looks - 1);
      if (looks > 0 || !existsSync(file)) return false;
      cpSync(file, to);
      return true;
    },
    publishPackage: (tarball, name, version, packageTags) => {
      write(`${name}@${version}`);
      mkdirSync(join(root, "npm"), { recursive: true });
      cpSync(tarball, join(root, "npm", `${name}-${version}.tgz`));
      hidden.set(join(root, "npm", `${name}-${version}.tgz`), lag);
      const all = tags();
      all[name] = { ...all[name], ...Object.fromEntries(packageTags.map((tag) => [tag, version])) };
      writeFileSync(tagsFile, `${JSON.stringify(all, null, 2)}\n`);
    },
    taggedVersion: (name, tag) => tags()[name]?.[tag],
    proposeFile: (branch, title, body, path, content) => {
      write(`the pull request ${branch}`);
      const folder = join(root, "pulls", branch);
      mkdirSync(join(folder, dirname(path)), { recursive: true });
      writeFileSync(join(folder, "title"), `${title}\n`);
      writeFileSync(join(folder, "body"), `${body}\n`);
      writeFileSync(join(folder, path), content);
    },
  };
};

/** GitHub releases through `gh`, the npm registry through `npm`, in the checkout's repository. */
const githubRemote = (): Remote => {
  const fetched = mkdtempSync(join(tmpdir(), "nightshift-release-"));
  const fetchAsset = (tag: string, name: string, to: string): boolean => {
    const folder = mkdtempSync(join(fetched, "asset-"));
    if (attempt("gh", ["release", "download", tag, "--pattern", name, "--dir", folder], repoRoot) === undefined || !existsSync(join(folder, name))) return false;
    cpSync(join(folder, name), to);
    return true;
  };
  return {
    name: "github",
    // npm takes a package at once and shows it within minutes.
    settles: { looks: 40, seconds: 15 },
    uploadAsset: (tag, file) => {
      run("gh", ["release", "upload", tag, file], repoRoot);
    },
    isPublished: (tag) => run("gh", ["release", "view", tag, "--json", "isDraft", "--jq", ".isDraft"], repoRoot).trim() === "false",
    publishRelease: (tag) => {
      run("gh", ["release", "edit", tag, "--draft=false"], repoRoot);
    },
    downloadAsset: fetchAsset,
    downloadPackage: (name, version, to) => {
      const folder = mkdtempSync(join(fetched, "package-"));
      const packed = attempt(...npm(["pack", `${name}@${version}`, "--silent", "--prefer-online", "--pack-destination", folder]));
      const file = packed?.trim().split("\n").at(-1);
      if (file === undefined || file === "" || !existsSync(join(folder, file))) return false;
      cpSync(join(folder, file), to);
      return true;
    },
    publishPackage: (tarball, name, version, packageTags) => {
      const [first = "latest", ...rest] = packageTags;
      run(...npm(["publish", tarball, "--access", "public", "--provenance", "--tag", first]));
      for (const tag of rest) run(...npm(["dist-tag", "add", `${name}@${version}`, tag]));
    },
    taggedVersion: (name, tag) => {
      const version = attempt(...npm(["view", `${name}@${tag}`, "version"]))?.trim();
      return version === undefined || version === "" ? undefined : version;
    },
    proposeFile: (branch, title, body, path, content) => {
      run("git", ["switch", "--force-create", branch], repoRoot);
      writeFileSync(join(repoRoot, path), content);
      run("git", ["add", path], repoRoot);
      run("git", ["commit", "--message", title, "--message", body], repoRoot);
      run("git", ["push", "--force", "origin", branch], repoRoot);
      if (attempt("gh", ["pr", "view", branch, "--json", "state", "--jq", ".state"], repoRoot)?.trim() !== "OPEN") {
        run("gh", ["pr", "create", "--head", branch, "--title", title, "--body", body], repoRoot);
      }
    },
  };
};

const remoteNamed = (spec: string): Remote => {
  if (spec === "github") return githubRemote();
  if (spec.startsWith("folder:") && spec.length > "folder:".length) return folderRemote(resolve(spec.slice("folder:".length)));
  return fail(`--remote takes github or folder:<path>, got ${spec}`);
};

/** One step of a release: publish `what` unless the remote already holds the same content. */
interface Step {
  readonly what: string;
  /** The digest of what the remote holds now, undefined when it holds nothing. */
  readonly held: string | undefined;
  readonly wanted: string;
  readonly publish: () => void;
}

/** Run the steps, or print them. A step whose content is already published is left alone. */
const carryOut = (steps: readonly Step[], publish: boolean): void => {
  const clash = steps.find((step) => step.held !== undefined && step.held !== step.wanted);
  if (clash !== undefined) {
    fail(`${clash.what} is already published with other content (${clash.held ?? ""}, this build is ${clash.wanted}); a published file is never replaced, so release a new version`);
  }
  for (const step of steps) {
    if (step.held !== undefined) say(`  kept      ${step.what} (already published, same content)`);
    else if (!publish) say(`  would     publish ${step.what}`);
    else {
      step.publish();
      say(`  published ${step.what}`);
    }
  }
};

const stagingFolder = (): string => mkdtempSync(join(tmpdir(), "nightshift-staged-"));

const filesUnder = (folder: string, prefix = ""): string[] =>
  readdirSync(join(folder, prefix), { withFileTypes: true })
    .flatMap((entry) => (entry.isDirectory() ? filesUnder(folder, join(prefix, entry.name)) : [join(prefix, entry.name)]))
    .sort(byCodeUnit);

/**
 * What a file holds, as one digest. An archive is read by its members, each path with its
 * SHA-256, since two archives of the same files differ in their bytes; any other file by its own.
 */
const contentDigest = (file: string): string => {
  if (!/\.(tgz|tar\.gz)$/.test(file)) return sha256(file);
  const folder = stagingFolder();
  try {
    run(tar, ["-xzf", file, "-C", folder]);
    const listing = join(stagingFolder(), "listing");
    writeFileSync(listing, filesUnder(folder).map((member) => `${sha256(join(folder, member))}  ${member.replaceAll("\\", "/")}\n`).join(""));
    return sha256(listing);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
};

/** What `read` makes of `member` unpacked from the gzipped tar `tarball`. */
const ofMember = (tarball: string, member: string, read: (file: string) => string): string => {
  const folder = stagingFolder();
  try {
    run(tar, ["-xzf", tarball, "-C", folder, member]);
    return read(join(folder, member));
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
};

/** The SHA-256 of `member` inside the gzipped tar `tarball`. */
const memberDigest = (tarball: string, member: string): string => ofMember(tarball, member, sha256);

/** The text of `member` inside the gzipped tar `tarball`. */
const memberText = (tarball: string, member: string): string => ofMember(tarball, member, (file) => readFileSync(file, "utf8"));

/** A release's asset as the remote holds it, fetched; undefined when it is not there. */
const heldAsset = (remote: Remote, tag: string, name: string): string | undefined => {
  const file = join(stagingFolder(), name);
  return remote.downloadAsset(tag, name, file) ? file : undefined;
};

/** A published package's tarball, fetched; undefined when that version is not published. */
const heldPackage = (remote: Remote, name: string, version: string): string | undefined => {
  const file = join(stagingFolder(), `${name}-${version}.tgz`);
  return remote.downloadPackage(name, version, file) ? file : undefined;
};

/** A package just published, fetched once the registry shows it; undefined when it never does. */
const settledPackage = (remote: Remote, name: string, version: string): string | undefined => {
  for (let look = 1; ; look += 1) {
    const held = heldPackage(remote, name, version);
    if (held !== undefined || look >= remote.settles.looks) return held;
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, remote.settles.seconds * 1000);
  }
};

const digestOf = (file: string | undefined): string | undefined => (file === undefined ? undefined : contentDigest(file));

const packageStep = (remote: Remote, tarball: string, name: string, version: string, tags: readonly string[]): Step => ({
  what: `${name}@${version} on npm`,
  held: digestOf(heldPackage(remote, name, version)),
  wanted: contentDigest(tarball),
  publish: () => {
    remote.publishPackage(tarball, name, version, tags);
  },
});

const assetStep = (remote: Remote, tag: string, file: string): Step => ({
  what: `${basename(file)} on the release ${tag}`,
  held: digestOf(heldAsset(remote, tag, basename(file))),
  wanted: contentDigest(file),
  publish: () => {
    remote.uploadAsset(tag, file);
  },
});

/**
 * Publish the release once it holds every file as this build made it. GitHub locks a published
 * release's files, so each is read again first: until then anyone who may write could change them.
 */
const closeRelease = (remote: Remote, tag: string, files: readonly string[]): void => {
  if (remote.isPublished(tag)) {
    say(`  kept      the release ${tag} (already published)`);
    return;
  }
  for (const file of files) {
    if (digestOf(heldAsset(remote, tag, basename(file))) !== contentDigest(file)) fail(`${basename(file)} on the release ${tag} is not the file this build made; the release stays a draft`);
  }
  remote.publishRelease(tag);
  say(`  published the release ${tag}`);
};

const targetsOf = (named: string | undefined): string[] => {
  const all = [...new Set(platforms.map((p) => p.asset))];
  if (named === undefined) return all;
  const chosen = named.split(",").filter((name) => name.length > 0);
  const unknown = chosen.find((name) => !all.includes(name));
  if (unknown !== undefined) fail(`--targets names ${unknown}; known: ${all.join(", ")}`);
  return chosen;
};

const releaseCore = (remote: Remote, binaries: string, targets: readonly string[], publish: boolean): void => {
  const version = versions().core;
  const tag = `core-v${version}`;
  const missing = targets.filter((asset) => !existsSync(join(binaries, assetName(asset))));
  if (missing.length > 0) {
    fail(`${binaries} holds no ${missing.map(assetName).join(", ")}; every target is built before any is published, so nothing was published`);
  }
  const out = stagingFolder();
  packageRelease({ out, cores: targets.map((asset) => `${asset}=${join(binaries, assetName(asset))}`), pin: true, screens: "", only: ["core"] });
  const cores = targets.map((asset) => ({ asset, name: assetName(asset), sha256: sha256(join(out, "assets", assetName(asset))) }));
  say(`core ${version} to ${remote.name}`);
  const steps: Step[] = [];
  const files = [...cores.map((c) => c.name), "SHA256SUMS", "contract.txt"].map((name) => join(out, "assets", name));
  for (const file of files) steps.push(assetStep(remote, tag, file));
  const packages = platforms
    .filter((p) => targets.includes(p.asset))
    .map((platform) => ({
      name: corePackage(platform),
      tarball: join(out, "npm", `${corePackage(platform)}-${version}.tgz`),
      member: `package/bin/${platform.os === "win32" ? "ns.exe" : "ns"}`,
      core: cores.find((c) => c.asset === platform.asset) ?? fail(`no core for ${platform.asset}`),
    }));
  for (const p of packages) {
    // The package carries the release asset itself, byte for byte.
    if (memberDigest(p.tarball, p.member) !== p.core.sha256) fail(`${basename(p.tarball)} does not carry the ${p.core.asset} asset`);
    steps.push(packageStep(remote, p.tarball, p.name, version, ["latest"]));
  }
  carryOut(steps, publish);
  const manifest = pinned(readFileSync(pinFile, "utf8"), version, checkoutContract(), cores);
  if (!publish) {
    say(`  would     verify every published file, then propose ${PIN_PATH}:`);
    say(manifest.replace(/^/gm, "            ").trimEnd());
    return;
  }
  // The pin moves only to files that are published and read back with the digest it records.
  for (const core of cores) {
    const held = heldAsset(remote, tag, core.name);
    if (held === undefined || sha256(held) !== core.sha256) fail(`${core.name} on the release ${tag} does not read back as ${core.sha256}; the pin stays where it is`);
  }
  for (const p of packages) {
    const held = settledPackage(remote, p.name, version);
    if (held === undefined || memberDigest(held, p.member) !== p.core.sha256) fail(`${p.name}@${version} on npm does not read back with the ${p.core.asset} core; the pin stays where it is`);
  }
  say("  verified  every published file reads back with its digest");
  closeRelease(remote, tag, files);
  if (readFileSync(pinFile, "utf8") === manifest) {
    say(`  kept      ${PIN_PATH} (already pins core ${version})`);
    return;
  }
  const pinnedNow = readPin(readFileSync(pinFile, "utf8")).version;
  const kind = version.split(".").slice(0, 2).join(".") === pinnedNow.split(".").slice(0, 2).join(".") ? "fix" : "feat";
  remote.proposeFile(`release/pin-core-${version}`, `${kind}: run core ${version}`, `The plugin runs core ${version}: its assets are published on the release ${tag} and read back with the digests this pins.`, PIN_PATH, manifest);
  say(`  proposed  ${PIN_PATH} pinning core ${version}`);
};

/** The newest screens published for `contract`, fetched, checked and unpacked; their folder. */
const publishedScreens = (remote: Remote, contract: string): string => {
  const version = remote.taggedVersion(UI_PACKAGE, contractTag(contract));
  if (version === undefined) fail(`no screens are published for the contract ${contract} the pinned core speaks; release the app first`);
  const tag = `app-v${version}`;
  const folder = stagingFolder();
  const name = `nightshift-ui-${version}.tar.gz`;
  const file = join(folder, name);
  if (!remote.downloadAsset(tag, name, file) || !remote.downloadAsset(tag, `${name}.sha256`, `${file}.sha256`)) fail(`the release ${tag} holds no ${name} with its checksum`);
  const recorded = readFileSync(`${file}.sha256`, "utf8").trim().split(/\s+/)[0];
  if (recorded !== sha256(file)) fail(`${name} from the release ${tag} does not match its published checksum`);
  run(tar, ["-xzf", file, "-C", folder]);
  const built = JSON.parse(readFileSync(join(folder, "nightshift-ui", "manifest.json"), "utf8")) as { version: string; contract: string };
  if (built.version !== version || built.contract !== contract) fail(`${name} is version ${built.version} for contract ${built.contract}, not ${version} for ${contract}`);
  return join(folder, "nightshift-ui");
};

const releasePlugin = (remote: Remote, targets: readonly string[], pinPath: string, publish: boolean): void => {
  const version = versions().plugin;
  const tag = `v${version}`;
  const manifest = readFileSync(pinPath, "utf8");
  const pin = readPin(manifest);
  if (pin.contract === undefined) fail(`${PIN_PATH} names no contract; pin a released core first`);
  say(`plugin ${version} to ${remote.name}, running core ${pin.version}`);
  const fetched = stagingFolder();
  const cores = targets.map((asset) => {
    const row = pin.assets.get(asset) ?? fail(`${PIN_PATH} pins no ${asset} core`);
    const file = join(fetched, row.name);
    if (!remote.downloadAsset(`core-v${pin.version}`, row.name, file)) fail(`the release core-v${pin.version} holds no ${row.name}; the plugin ships only a published core`);
    return `${asset}=${file}`;
  });
  const screens = publishedScreens(remote, pin.contract);
  const out = stagingFolder();
  // Packaging checks each fetched core against the pin, digest for digest.
  packageRelease({ out, cores, pin: false, manifest, screens, only: ["plugin"] });
  const files = readdirSync(join(out, "native")).sort(byCodeUnit).map((name) => join(out, "native", name));
  const steps = files.map((file) => assetStep(remote, tag, file));
  steps.push(packageStep(remote, join(out, "npm", `${AGENTS_PACKAGE}-${version}.tgz`), AGENTS_PACKAGE, version, ["latest"]));
  carryOut(steps, publish);
  if (publish) closeRelease(remote, tag, files);
};

/** The screens npm installs for `latest`; undefined when none are published. */
const latestScreens = (remote: Remote): Screens | undefined => {
  const version = remote.taggedVersion(UI_PACKAGE, "latest");
  if (version === undefined) return undefined;
  const tarball = heldPackage(remote, UI_PACKAGE, version) ?? fail(`${UI_PACKAGE}@${version} is the latest on npm and could not be fetched`);
  return JSON.parse(memberText(tarball, "package/dist/manifest.json")) as Screens;
};

const releaseApp = (remote: Remote, publish: boolean): void => {
  const version = versions().app;
  const tag = `app-v${version}`;
  const out = stagingFolder();
  packageRelease({ out, cores: [], pin: false, screens: join(appRoot, "dist", "ui"), only: ["app"] });
  const contract = (JSON.parse(readFileSync(join(appRoot, "dist", "ui", "manifest.json"), "utf8")) as { contract: string }).contract;
  say(`app ${version} to ${remote.name}, screens for contract ${contract}`);
  const latest = latestScreens(remote);
  const problem = latest === undefined ? undefined : lineProblem({ version, contract }, latest);
  if (problem !== undefined) fail(problem);
  const archive = join(out, "ui", `nightshift-ui-${version}.tar.gz`);
  carryOut(
    [assetStep(remote, tag, archive), packageStep(remote, join(out, "npm", `${UI_PACKAGE}-${version}.tgz`), UI_PACKAGE, version, [contractTag(contract), "latest"])],
    publish,
  );
  // The checksum names the bytes of the archive the release holds, which an earlier run may have published.
  const name = basename(archive);
  const held = heldAsset(remote, tag, name);
  const checksum = heldAsset(remote, tag, `${name}.sha256`);
  if (checksum !== undefined) {
    if (held === undefined || readFileSync(checksum, "utf8").trim().split(/\s+/)[0] !== sha256(held)) fail(`${name}.sha256 on the release ${tag} does not name the archive beside it`);
    say(`  kept      ${name}.sha256 on the release ${tag} (already published, names the archive)`);
  } else if (!publish || held === undefined) {
    say(`  would     publish ${name}.sha256 on the release ${tag}`);
    say(`  would     verify the archive, then propose ${SCREENS_PIN_PATH} naming screens ${version}`);
    return;
  } else {
    writeFileSync(`${held}.sha256`, `${sha256(held)}  ${name}\n`);
    remote.uploadAsset(tag, `${held}.sha256`);
    say(`  published ${name}.sha256 on the release ${tag}`);
  }
  if (!publish) return;
  const read = heldAsset(remote, tag, name);
  if (read === undefined || sha256(read) !== sha256(held)) fail(`${name} on the release ${tag} does not read back with its digest; the plugin keeps the screens it names`);
  closeRelease(remote, tag, [held, checksum ?? `${held}.sha256`]);
  const current = readFileSync(screensPinFile, "utf8");
  const manifest = screensPinned(current, version, contract, sha256(held));
  if (current === manifest) {
    say(`  kept      ${SCREENS_PIN_PATH} (already names screens ${version})`);
    return;
  }
  remote.proposeFile(`release/screens-${version}`, `chore: ship screens ${version}`, `The plugin ships screens ${version}: their archive is published on the release ${tag} and reads back with the digest this names.`, SCREENS_PIN_PATH, manifest);
  say(`  proposed  ${SCREENS_PIN_PATH} naming screens ${version}`);
};

const main = (): void => {
  const { values, positionals } = parseArgs({
    options: {
      remote: { type: "string" },
      binaries: { type: "string" },
      targets: { type: "string" },
      "pin-file": { type: "string" },
      publish: { type: "boolean", default: false },
    },
    allowPositionals: true,
    strict: true,
  });
  const remote = remoteNamed(values.remote ?? fail("--remote names where the release goes: github or folder:<path>"));
  const [component, ...extra] = positionals;
  if (extra.length > 0) fail(`one component at a time, got ${positionals.join(" ")}`);
  switch (component) {
    case "core":
      releaseCore(remote, resolve(values.binaries ?? fail("core takes --binaries <folder of ns-<asset> files>")), targetsOf(values.targets), values.publish);
      break;
    case "plugin":
      releasePlugin(remote, targetsOf(values.targets), resolve(values["pin-file"] ?? pinFile), values.publish);
      break;
    case "app":
      releaseApp(remote, values.publish);
      break;
    default:
      fail(`names a component: core, plugin or app, got ${component ?? "nothing"}`);
  }
};

try {
  main();
} catch (error) {
  process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
  process.exit(1);
}
