import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  root: here("./ui"),
  plugins: [react()],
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
