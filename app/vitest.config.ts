import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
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
  test: {
    testTimeout: 20000,
    coverage: {
      provider: "v8",
      reporter: ["lcov", "text-summary"],
      reportsDirectory: "coverage",
      include: ["contracts/**/*.ts", "server/**/*.ts", "ui/src/**/*.{ts,tsx}"],
      exclude: ["**/*.test.{ts,tsx}", "**/*.d.ts", "server/test/**"],
    },
    projects: [
      {
        extends: true,
        test: { name: "server", include: ["server/**/*.test.ts", "server-tests/**/*.test.ts", "contracts/**/*.test.ts"], environment: "node" },
      },
      {
        extends: true,
        test: {
          name: "ui",
          include: ["ui/src/**/*.test.{ts,tsx}"],
          environment: "jsdom",
          setupFiles: ["ui/test/setup.ts"],
          css: { modules: { classNameStrategy: "non-scoped" } },
        },
      },
    ],
  },
});
