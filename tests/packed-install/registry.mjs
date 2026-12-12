#!/usr/bin/env node
// A read-only npm registry over a folder of packed tarballs, for installing a release's packages
// with npm alone before they are published:
//
//   node registry.mjs <folder of .tgz> [port]
//
// It prints `registry http://127.0.0.1:<port>` once it listens. A package it does not hold answers
// 404, as the public registry does for a name nobody published.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";

const [folder, port = "0"] = process.argv.slice(2);
if (folder === undefined) {
  process.stderr.write("usage: registry.mjs <folder of .tgz> [port]\n");
  process.exit(2);
}

const tarballs = new Map();
const packages = new Map();
for (const file of readdirSync(folder).filter((name) => name.endsWith(".tgz"))) {
  const path = join(folder, file);
  const bytes = readFileSync(path);
  const manifest = JSON.parse(execFileSync("tar", ["-xzOf", path, "package/package.json"], { encoding: "utf8" }));
  const dist = {
    shasum: createHash("sha1").update(bytes).digest("hex"),
    integrity: `sha512-${createHash("sha512").update(bytes).digest("base64")}`,
  };
  tarballs.set(file, bytes);
  const versions = packages.get(manifest.name) ?? new Map();
  versions.set(manifest.version, { manifest, file, dist });
  packages.set(manifest.name, versions);
}

// dist-tags.json beside the tarballs names each package's tags; `latest` is the highest version
// without one.
const tagsFile = join(folder, "dist-tags.json");
const tags = existsSync(tagsFile) ? JSON.parse(readFileSync(tagsFile, "utf8")) : {};

const packument = (name, versions, origin) => {
  const latest = [...versions.keys()].sort((a, b) => a.localeCompare(b, undefined, { numeric: true })).at(-1);
  return {
    name,
    "dist-tags": { latest, ...tags[name] },
    versions: Object.fromEntries(
      [...versions].map(([version, { manifest, file, dist }]) => [
        version,
        { ...manifest, dist: { ...dist, tarball: `${origin}/-/tarballs/${file}` } },
      ]),
    ),
  };
};

const server = createServer((request, response) => {
  const origin = `http://${request.headers.host}`;
  const path = decodeURIComponent(new URL(request.url, origin).pathname);
  const tarball = path.startsWith("/-/tarballs/") ? tarballs.get(path.slice("/-/tarballs/".length)) : undefined;
  if (tarball !== undefined) {
    response.writeHead(200, { "content-type": "application/octet-stream", "content-length": tarball.length });
    response.end(tarball);
    return;
  }
  const versions = packages.get(path.slice(1));
  if (versions === undefined) {
    response.writeHead(404, { "content-type": "application/json" });
    response.end(JSON.stringify({ error: "not found" }));
    return;
  }
  response.writeHead(200, { "content-type": "application/json" });
  response.end(JSON.stringify(packument(path.slice(1), versions, origin)));
});

server.listen(Number(port), "127.0.0.1", () => {
  process.stdout.write(`registry http://127.0.0.1:${server.address().port}\n`);
});
