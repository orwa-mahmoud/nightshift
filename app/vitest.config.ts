import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["server/**/*.test.ts", "contracts/**/*.test.ts", "ui/src/**/*.test.{ts,tsx}"],
    testTimeout: 20000,
  },
});
