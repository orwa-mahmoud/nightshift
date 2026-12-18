import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";
import { contractDigest } from "./tools/contract-digest.js";

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));

/** Beside the page, the screens' version and the digest of the contract they were built against. */
const manifest = (): Plugin => ({
  name: "nightshift-manifest",
  apply: "build",
  writeBundle(options) {
    const { version } = JSON.parse(readFileSync(here("./package.json"), "utf8")) as { version: string };
    const outDir = options.dir ?? here("./dist/ui");
    writeFileSync(join(outDir, "manifest.json"), `${JSON.stringify({ version, contract: contractDigest(here("./contracts")) }, null, 2)}\n`);
  },
});

export default defineConfig({
  root: here("./ui"),
  plugins: [react(), manifest()],
  resolve: {
    alias: {
      "@contracts": here("./contracts"),
      "@app": here("./ui/src/app"),
      "@features": here("./ui/src/features"),
      "@shared": here("./ui/src/shared"),
      "@core": here("./ui/src/core"),
    },
  },
  build: {
    outDir: here("./dist/ui"),
    emptyOutDir: true,
  },
});
